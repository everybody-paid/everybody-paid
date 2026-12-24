//! The money of one lot, and every way it can move. Plain arithmetic: no time, no names, no network.
//! The contract decides *when* a step is allowed, this crate decides *where the money goes*.
//!
//! For every lot, after every step:
//! `paid_in + from_above == held + reserved + due + passed_down + released + awarded + refunded`
//! and `0 <= returned_above <= from_above`. All amounts are zero or more.
#![no_std]
#![forbid(unsafe_code)]

pub const BPS: i128 = 10_000;

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum BooksError {
    /// Zero or negative where an amount is needed.
    BadAmount,
    /// More than the lot holds.
    MoreThanHeld,
    /// More than is set aside for claims.
    MoreThanReserved,
    /// Outside the range of the numbers. Unreachable within the limits of the contract.
    Overflow,
}

#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub struct Book {
    pub held: i128,
    pub reserved: i128,
    pub due: i128,
    pub paid_in: i128,
    pub from_above: i128,
    /// The part of `from_above` that went back into the lot above.
    pub returned_above: i128,
    /// Set aside for lots below, net of what came back from them.
    pub passed_down: i128,
    pub released: i128,
    pub awarded: i128,
    pub refunded: i128,
}

/// Where a claim's money goes when the claim ends without an award.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Freed {
    /// The work is not completed yet.
    NotCompleted,
    /// Completed, and the claim was opened before that: the first part would already be paid out.
    ClaimedBeforeCompletion { first_bps: u32 },
    /// Completed, and the claim was opened afterwards.
    ClaimedAfterCompletion,
    /// The defects period is over.
    Over,
}

/// What `give_back` did: `into_above` stays in the account, `to_wallet` leaves it.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub struct Back {
    pub into_above: i128,
    pub to_wallet: i128,
}

fn add(a: i128, b: i128) -> Result<i128, BooksError> {
    a.checked_add(b).ok_or(BooksError::Overflow)
}

fn sub(a: i128, b: i128) -> Result<i128, BooksError> {
    a.checked_sub(b).ok_or(BooksError::Overflow)
}

/// `amount * bps / 10000`, rounded down.
pub fn part(amount: i128, bps: u32) -> Result<i128, BooksError> {
    amount.checked_mul(i128::from(bps)).map(|x| x / BPS).ok_or(BooksError::Overflow)
}

/// The rate that applies to an invoice. After completion the first part is not held back any more.
pub fn invoice_rate(rate_bps: u32, first_bps: u32, completed: bool) -> Result<u32, BooksError> {
    if !completed {
        return Ok(rate_bps);
    }
    let rest = 10_000u32.checked_sub(first_bps).ok_or(BooksError::Overflow)?;
    rate_bps.checked_mul(rest).map(|x| x / 10_000).ok_or(BooksError::Overflow)
}

impl Book {
    /// What this lot can still set aside for the lots below. The rest, `min_own_bps` of what is still
    /// there (kept here or passed down), stays reachable for claims against its own payee. Money that
    /// was released, awarded or given back does not count: it can no longer be claimed.
    pub fn passable(&self, min_own_bps: u32) -> Result<i128, BooksError> {
        let free = 10_000u32.checked_sub(min_own_bps).ok_or(BooksError::Overflow)?;
        let there = add(add(self.held, self.reserved)?, self.passed_down)?;
        let cap = sub(part(there, free)?, self.passed_down)?;
        Ok(cap.min(self.held).max(0))
    }

    /// Books the holdback of an invoice. `above` is the lot above, only if it may feed this one, with
    /// its own-share rule and the most it may still give to this lot. Returns `(from_above, from_payer)`.
    pub fn hold(
        &mut self,
        holdback: i128,
        above: Option<(&mut Book, u32, i128)>,
    ) -> Result<(i128, i128), BooksError> {
        if holdback < 0 {
            return Err(BooksError::BadAmount);
        }
        let from_above = match above {
            Some((parent, min_own_bps, room)) => {
                let x = holdback.min(parent.passable(min_own_bps)?).min(room.max(0));
                parent.held = sub(parent.held, x)?;
                parent.passed_down = add(parent.passed_down, x)?;
                x
            }
            None => 0,
        };
        let from_payer = sub(holdback, from_above)?;
        self.held = add(self.held, holdback)?;
        self.from_above = add(self.from_above, from_above)?;
        self.paid_in = add(self.paid_in, from_payer)?;
        Ok((from_above, from_payer))
    }

    /// Money for work that was paid for and could not be sent: it waits for the payee, no claim reaches it.
    pub fn park(&mut self, amount: i128) -> Result<(), BooksError> {
        if amount <= 0 {
            return Err(BooksError::BadAmount);
        }
        self.paid_in = add(self.paid_in, amount)?;
        self.due = add(self.due, amount)?;
        Ok(())
    }

    /// Completion: the first part becomes due. Returns it.
    pub fn complete(&mut self, first_bps: u32) -> Result<i128, BooksError> {
        let first = part(self.held, first_bps)?.min(self.held);
        self.held = sub(self.held, first)?;
        self.due = add(self.due, first)?;
        Ok(first)
    }

    /// End of the defects period: everything that is not claimed becomes due.
    pub fn mature(&mut self) -> Result<i128, BooksError> {
        let all = self.held;
        self.due = add(self.due, all)?;
        self.held = 0;
        Ok(all)
    }

    /// A claim sets money aside.
    pub fn reserve(&mut self, amount: i128) -> Result<(), BooksError> {
        self.check_held(amount)?;
        self.held = sub(self.held, amount)?;
        self.reserved = add(self.reserved, amount)?;
        Ok(())
    }

    /// A claim, or the rest of one, ends without an award.
    pub fn free(&mut self, amount: i128, state: Freed) -> Result<(), BooksError> {
        self.take_reserved(amount)?;
        let due = match state {
            Freed::NotCompleted | Freed::ClaimedAfterCompletion => 0,
            Freed::ClaimedBeforeCompletion { first_bps } => part(amount, first_bps)?.min(amount),
            Freed::Over => amount,
        };
        self.due = add(self.due, due)?;
        self.held = add(self.held, sub(amount, due)?)?;
        Ok(())
    }

    /// Part of a claim is awarded to the claimant. See `send_back` for where it goes.
    pub fn award(&mut self, amount: i128, above: Option<&mut Book>) -> Result<Back, BooksError> {
        self.take_reserved(amount)?;
        self.awarded = add(self.awarded, amount)?;
        self.send_back(amount, above)
    }

    /// The payee gives money up in favour of the payer.
    pub fn refund(&mut self, amount: i128, above: Option<&mut Book>) -> Result<Back, BooksError> {
        self.check_held(amount)?;
        self.held = sub(self.held, amount)?;
        self.refunded = add(self.refunded, amount)?;
        self.send_back(amount, above)
    }

    /// Money that leaves this lot towards its payer. `above` is the payer's own lot while its defects
    /// period runs: what this lot had received from above goes back up into it, only the payer's own
    /// money reaches his wallet. `None` when the payer is the client, or when his lot is over.
    fn send_back(&mut self, amount: i128, above: Option<&mut Book>) -> Result<Back, BooksError> {
        let Some(parent) = above else {
            return Ok(Back { into_above: 0, to_wallet: amount });
        };
        let x = amount.min(sub(self.from_above, self.returned_above)?);
        self.returned_above = add(self.returned_above, x)?;
        parent.passed_down = sub(parent.passed_down, x)?;
        parent.held = add(parent.held, x)?;
        Ok(Back { into_above: x, to_wallet: sub(amount, x)? })
    }

    /// Takes everything that is due, to be sent to the payee.
    pub fn take_due(&mut self) -> Result<i128, BooksError> {
        let amount = self.due;
        self.released = add(self.released, amount)?;
        self.due = 0;
        Ok(amount)
    }

    /// The transfer did not go through: the money stays due.
    pub fn put_back(&mut self, amount: i128) -> Result<(), BooksError> {
        self.released = sub(self.released, amount)?;
        self.due = add(self.due, amount)?;
        Ok(())
    }

    /// What this lot has in the account.
    pub fn in_account(&self) -> Result<i128, BooksError> {
        add(add(self.held, self.reserved)?, self.due)
    }

    /// The identity of the crate header.
    pub fn balances(&self) -> bool {
        let all = [
            self.held,
            self.reserved,
            self.due,
            self.paid_in,
            self.from_above,
            self.returned_above,
            self.passed_down,
            self.released,
            self.awarded,
            self.refunded,
        ];
        let out = [self.held, self.reserved, self.due, self.passed_down, self.released, self.awarded]
            .iter()
            .try_fold(self.refunded, |sum, x| sum.checked_add(*x));
        all.iter().all(|x| *x >= 0)
            && self.returned_above <= self.from_above
            && out.is_some()
            && out == self.paid_in.checked_add(self.from_above)
    }

    fn check_held(&self, amount: i128) -> Result<(), BooksError> {
        if amount <= 0 {
            return Err(BooksError::BadAmount);
        }
        if amount > self.held {
            return Err(BooksError::MoreThanHeld);
        }
        Ok(())
    }

    fn take_reserved(&mut self, amount: i128) -> Result<(), BooksError> {
        if amount < 0 {
            return Err(BooksError::BadAmount);
        }
        if amount > self.reserved {
            return Err(BooksError::MoreThanReserved);
        }
        self.reserved = sub(self.reserved, amount)?;
        Ok(())
    }
}
