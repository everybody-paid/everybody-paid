//! Money in and money out: invoices, release, refund, and the way back to a claimant.

use holdback_books as books;
use soroban_sdk::{xdr::ToXdr, Address, BytesN, Env};

use crate::{
    applications,
    desk::Desk,
    error::Error,
    limits, record, settle,
    types::{Lot, LotStatus, Receipt},
};

/// Feeds the holdback from the lot above where all locks are open: the client approved the lot and its
/// highest amount is not used up, the certifier is still the same, and the payer's own work is not yet
/// completed. After completion the own share can only be claimed, never passed on.
pub fn hold(desk: &mut Desk, lot: &mut Lot, holdback: i128) -> Result<(i128, i128), Error> {
    let mut above = match lot.parent {
        Some(parent) if lot.approved => {
            let above = settle::lot(desk, parent)?;
            let open = settle::accepted(&above)
                && !settle::completed(&above)
                && above.terms.certifier == lot.terms.certifier;
            open.then_some(above)
        }
        _ => None,
    };
    let min_own = desk.terms.min_own_bps;
    let room = lot.limit.saturating_sub(lot.from_above.saturating_sub(lot.returned_above));
    let mut own = settle::book(lot);
    let split = match above.as_mut() {
        Some(above) => settle::on_book(above, |b| own.hold(holdback, Some((b, min_own, room))))?,
        None => own.hold(holdback, None).map_err(settle::refused)?,
    };
    settle::keep(lot, own);
    if let Some(above) = above {
        desk.put_lot(&above);
    }
    Ok(split)
}

pub fn pay_invoice(e: &Env, id: u32, number: u32, gross: i128, doc: BytesN<32>) -> Result<Receipt, Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    lot.payer.require_auth();
    settle::require_running(&lot, desk.now)?;
    if Some(number) != lot.invoices.checked_add(1) {
        return Err(Error::WrongInvoiceNumber);
    }
    // A payment from the side would break the application that includes this lot.
    if applications::locked(&mut desk, &lot)? {
        return Err(Error::Included);
    }
    if gross <= 0 || gross > limits::MAX_GROSS {
        return Err(Error::BadAmount);
    }
    let rate = books::invoice_rate(lot.terms.rate_bps, lot.terms.first_bps, settle::completed(&lot))
        .map_err(settle::refused)?;
    let holdback = books::part(gross, rate).map_err(settle::refused)?;
    if holdback == 0 && rate > 0 {
        return Err(Error::AmountTooSmall);
    }

    let net = gross - holdback;
    // Whoever paid this number early gets what he bought, and the payee what the invoice gives beyond.
    let sale = applications::read(e, id).filter(|app| app.number == number);
    let (buyer, bought) = match sale.and_then(|app| app.sold_to.map(|buyer| (buyer, app.bought))) {
        Some((_, bought)) if net < bought => return Err(Error::LessThanSigned),
        Some((buyer, bought)) => (Some(buyer), bought),
        None => (None, 0),
    };
    let (from_above, from_payer) = hold(&mut desk, &mut lot, holdback)?;
    lot.invoices = number;
    desk.state.owed = desk.state.owed.checked_add(from_payer).ok_or(Error::BadAmount)?;
    let amounts = [gross, net, holdback, from_above, from_payer, i128::from(number)];
    desk.note("invoice_paid", id, &lot.payer, &amounts, &doc);
    desk.put_lot(&lot);
    desk.save();

    // The payer's one signature covers both transfers with these amounts.
    let token = desk.token();
    if let Some(buyer) = buyer {
        token.transfer(&lot.payer, &buyer, &bought);
    }
    if net > bought {
        token.transfer(&lot.payer, &lot.payout, &(net - bought));
    }
    if from_payer > 0 {
        token.transfer(&lot.payer, &desk.me, &from_payer);
    }
    Ok(Receipt { net, holdback, from_above, from_payer, seq: desk.state.seq })
}

/// Sends what is due after a certificate or a decision. A token that refuses does not undo the
/// certificate: the money stays due and can be released later.
pub fn try_pay(desk: &mut Desk, lot: &mut Lot) -> Result<(), Error> {
    let amount = lot.due;
    if amount == 0 {
        return Ok(());
    }
    settle::on_book(lot, |b| b.take_due())?;
    desk.state.owed -= amount;
    desk.put_lot(lot);
    desk.save();
    let sent = matches!(desk.token().try_transfer(&desk.me, &lot.payout, &amount), Ok(Ok(())));
    let me = desk.me.clone();
    if sent {
        desk.note_plain("released", lot.id, &me, &[amount]);
        if settle::close_if_empty(desk, lot) {
            desk.put_lot(lot);
        }
    } else {
        settle::on_book(lot, |b| b.put_back(amount))?;
        desk.state.owed += amount;
        desk.put_lot(lot);
        desk.note_plain("payout_failed", lot.id, &me, &[amount]);
    }
    desk.save();
    Ok(())
}

/// Anybody may call. Returns what was sent: zero when the call only wrote down what time decided.
pub fn release(e: &Env, id: u32) -> Result<i128, Error> {
    let mut desk = Desk::open(e);
    let before = desk.state.seq;
    let mut lot = settle::lot(&mut desk, id)?;
    let amount = lot.due;
    if amount == 0 {
        if desk.state.seq == before {
            return Err(Error::NothingDue);
        }
        desk.save();
        return Ok(0);
    }
    settle::on_book(&mut lot, |b| b.take_due())?;
    desk.state.owed -= amount;
    let me = desk.me.clone();
    desk.note_plain("released", id, &me, &[amount]);
    settle::close_if_empty(&mut desk, &mut lot);
    desk.put_lot(&lot);
    desk.save();
    // Fails with the token's own error, and with it everything above is undone.
    desk.token().transfer(&desk.me, &lot.payout, &amount);
    Ok(amount)
}

/// Which money goes back.
pub enum Way {
    /// An awarded part of a claim, taken from what is set aside.
    Award,
    /// A gift of the payee, taken from what is held.
    Refund,
}

/// Sends money from a lot back towards the one who is owed it: the client, or the payer of the lot.
/// What had come from above goes back into the payer's own lot while that one is running.
pub fn send_back(
    desk: &mut Desk,
    lot: &mut Lot,
    amount: i128,
    by_client: bool,
    way: Way,
) -> Result<(), Error> {
    let claimant: Address = if by_client { desk.client.clone() } else { lot.payer.clone() };
    let mut above = match lot.parent {
        Some(parent) if !by_client => {
            let above = settle::lot(desk, parent)?;
            settle::running(&above, desk.now).then_some(above)
        }
        _ => None,
    };
    let mut own = settle::book(lot);
    let mut go = |parent: Option<&mut books::Book>| match way {
        Way::Award => own.award(amount, parent),
        Way::Refund => own.refund(amount, parent),
    };
    let back = match above.as_mut() {
        Some(above) => settle::on_book(above, |b| go(Some(b)))?,
        None => go(None).map_err(settle::refused)?,
    };
    settle::keep(lot, own);
    if let Some(above) = above {
        desk.put_lot(&above);
    }
    if by_client && lot.parent.is_some() {
        lot.to_client = lot.to_client.saturating_add(amount);
    }
    desk.state.owed -= back.to_wallet;
    desk.note_plain("sent_back", lot.id, &claimant, &[back.into_above, back.to_wallet]);
    desk.put_lot(lot);
    desk.save();
    if back.to_wallet > 0 {
        desk.token().transfer(&desk.me, &claimant, &back.to_wallet);
    }
    Ok(())
}

/// The payee gives money up in favour of the payer, for example after an invoice paid too high.
pub fn refund(e: &Env, id: u32, amount: i128, doc: BytesN<32>) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    lot.terms.payee.require_auth();
    settle::require_running(&lot, desk.now)?;
    if amount <= 0 {
        return Err(Error::BadAmount);
    }
    if amount > lot.held {
        return Err(Error::MoreThanHeld);
    }
    desk.note("refunded", id, &lot.terms.payee, &[amount], &doc);
    let by_client = lot.parent.is_none();
    send_back(&mut desk, &mut lot, amount, by_client, Way::Refund)
}

pub fn set_payout(e: &Env, id: u32, to: Address) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    lot.terms.payee.require_auth();
    if matches!(lot.status, LotStatus::Offered | LotStatus::Withdrawn) {
        return Err(Error::WrongStatus);
    }
    if to == desk.me {
        return Err(Error::BadLotTerms);
    }
    let what = e.crypto().sha256(&to.clone().to_xdr(e)).into();
    record::Payout { lot: id, to: to.clone() }.publish(e);
    lot.payout = to;
    desk.note("payout_changed", id, &lot.terms.payee, &[], &what);
    desk.put_lot(&lot);
    desk.save();
    Ok(())
}

/// Somebody sent the token straight to the address, which books nothing: an adjudicator, the one both
/// sides accept to decide, sends it back. Only what no lot is owed can leave this way.
pub fn return_stray(e: &Env, by: Address, to: Address, amount: i128) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    if !desk.terms.adjudicators.contains(&by) {
        return Err(Error::NotAParty);
    }
    by.require_auth();
    if to == desk.me {
        return Err(Error::BadLotTerms);
    }
    if amount <= 0 {
        return Err(Error::BadAmount);
    }
    let token = desk.token();
    if amount > token.balance(&desk.me).saturating_sub(desk.state.owed) {
        return Err(Error::MoreThanHeld);
    }
    let what = e.crypto().sha256(&to.clone().to_xdr(e)).into();
    record::Payout { lot: 0, to: to.clone() }.publish(e);
    desk.note("stray_returned", 0, &by, &[amount], &what);
    desk.save();
    token.transfer(&desk.me, &to, &amount);
    Ok(())
}
