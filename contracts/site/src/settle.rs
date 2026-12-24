//! What time has already decided. Runs before every function on the lot concerned, so that it does
//! not matter when somebody calls: a period counts from the moment it ran out.

use holdback_books::{Book, BooksError, Freed};

use crate::{
    desk::Desk,
    error::Error,
    types::{Case, CaseKind, CaseStatus, Lot, LotStatus},
};

pub fn book(lot: &Lot) -> Book {
    Book {
        held: lot.held,
        reserved: lot.reserved,
        due: lot.due,
        paid_in: lot.paid_in,
        from_above: lot.from_above,
        returned_above: lot.returned_above,
        passed_down: lot.passed_down,
        released: lot.released,
        awarded: lot.awarded,
        refunded: lot.refunded,
    }
}

pub fn keep(lot: &mut Lot, b: Book) {
    lot.held = b.held;
    lot.reserved = b.reserved;
    lot.due = b.due;
    lot.paid_in = b.paid_in;
    lot.from_above = b.from_above;
    lot.returned_above = b.returned_above;
    lot.passed_down = b.passed_down;
    lot.released = b.released;
    lot.awarded = b.awarded;
    lot.refunded = b.refunded;
}

/// The arithmetic refuses only what the checks before it should have refused already.
pub fn refused(error: BooksError) -> Error {
    match error {
        BooksError::MoreThanHeld | BooksError::MoreThanReserved => Error::MoreThanHeld,
        BooksError::BadAmount | BooksError::Overflow => Error::BadAmount,
    }
}

/// Runs `f` on the money of a lot and keeps the result.
pub fn on_book<T>(lot: &mut Lot, f: impl FnOnce(&mut Book) -> Result<T, BooksError>) -> Result<T, Error> {
    let mut b = book(lot);
    let out = f(&mut b).map_err(refused)?;
    keep(lot, b);
    Ok(out)
}

/// Accepted by its payee and not finished for good.
pub fn accepted(lot: &Lot) -> bool {
    matches!(lot.status, LotStatus::Open | LotStatus::Applied | LotStatus::Defects)
}

pub fn completed(lot: &Lot) -> bool {
    matches!(lot.status, LotStatus::Defects | LotStatus::Closed)
}

/// Accepted, and the defects period has not run out. Claims, payments and lots below are possible.
pub fn running(lot: &Lot, now: u64) -> bool {
    accepted(lot) && !(lot.status == LotStatus::Defects && now >= lot.defects_end)
}

/// Why `running` is false, as an error.
pub fn require_running(lot: &Lot, now: u64) -> Result<(), Error> {
    match lot.status {
        LotStatus::Closed => Err(Error::TooLate),
        LotStatus::Offered | LotStatus::Withdrawn => Err(Error::WrongStatus),
        _ if running(lot, now) => Ok(()),
        _ => Err(Error::TooLate),
    }
}

/// Ends a claim, or the rest of one, without an award.
pub fn free(desk: &Desk, lot: &mut Lot, amount: i128, before_completion: bool) -> Result<(), Error> {
    let state = if !completed(lot) {
        Freed::NotCompleted
    } else if desk.now >= lot.defects_end {
        Freed::Over
    } else if before_completion {
        Freed::ClaimedBeforeCompletion { first_bps: lot.terms.first_bps }
    } else {
        Freed::ClaimedAfterCompletion
    };
    on_book(lot, |b| b.free(amount, state))
}

/// Takes a case off the lot's list of open ones.
pub fn close_case(lot: &mut Lot, case: &mut Case, status: CaseStatus) {
    case.status = status;
    if let Some(at) = lot.open_cases.first_index_of(case.id) {
        lot.open_cases.remove(at);
    }
}

/// Marks the lot completed at `at`: the first part becomes due and the defects period starts.
/// Returns the first part. Open questions about completion are answered by this.
pub fn complete(desk: &mut Desk, lot: &mut Lot, at: u64) -> Result<i128, Error> {
    let first_bps = lot.terms.first_bps;
    let first = on_book(lot, |b| b.complete(first_bps))?;
    lot.completed_at = at;
    lot.defects_end = at.saturating_add(lot.terms.defects);
    lot.status = LotStatus::Defects;
    for id in lot.open_cases.iter() {
        let mut case = desk.case(id)?;
        if case.kind == CaseKind::Completion {
            close_case(lot, &mut case, CaseStatus::Settled);
            desk.put_case(&case);
        }
    }
    Ok(first)
}

/// Claims and questions whose periods ran out.
fn cases(desk: &mut Desk, lot: &mut Lot) -> Result<bool, Error> {
    let answer = desk.terms.periods.answer;
    let all_judges = desk.terms.periods.decide.saturating_mul(u64::from(desk.terms.adjudicators.len()));
    let me = desk.me.clone();
    let mut changed = false;
    for id in lot.open_cases.iter() {
        let mut case = desk.case(id)?;
        let answer_end = case.opened_at.saturating_add(answer);
        if case.status == CaseStatus::Waiting && desk.now >= answer_end {
            case.status = CaseStatus::Contested;
            case.contested_at = answer_end;
            desk.put_case(&case);
            desk.note_plain("claim_to_adjudicator", lot.id, &me, &[i128::from(id)]);
            changed = true;
        }
        if case.status == CaseStatus::Contested && desk.now >= case.contested_at.saturating_add(all_judges) {
            let mut amount = 0;
            if case.kind == CaseKind::Claim {
                amount = case.amount;
                free(desk, lot, amount, case.before_completion)?;
                case.amount = 0;
            }
            close_case(lot, &mut case, CaseStatus::Lapsed);
            desk.put_case(&case);
            desk.note_plain("claim_lapsed", lot.id, &me, &[i128::from(id), amount]);
            changed = true;
        }
    }
    Ok(changed)
}

/// Completion by silence of the certifier, or by the long stop date, whichever came first.
fn completion_by_time(desk: &mut Desk, lot: &mut Lot) -> Result<bool, Error> {
    if !matches!(lot.status, LotStatus::Open | LotStatus::Applied) {
        return Ok(false);
    }
    let silence = lot.applied_at.saturating_add(desk.terms.periods.certify);
    let silent = lot.status == LotStatus::Applied && desk.now >= silence;
    let stopped = desk.now >= lot.terms.long_stop;
    let (kind, at) = match (silent, stopped) {
        (true, true) if silence <= lot.terms.long_stop => ("certified_by_silence", silence),
        (_, true) => ("completed_by_date", lot.terms.long_stop),
        (true, false) => ("certified_by_silence", silence),
        (false, false) => return Ok(false),
    };
    let first = complete(desk, lot, at)?;
    let me = desk.me.clone();
    desk.note_plain(kind, lot.id, &me, &[i128::from(at), first]);
    Ok(true)
}

/// The end of the defects period, and the end of the lot once nothing is left in it.
fn defects_over(desk: &mut Desk, lot: &mut Lot) -> Result<bool, Error> {
    if lot.status != LotStatus::Defects || desk.now < lot.defects_end {
        return Ok(false);
    }
    let me = desk.me.clone();
    let mut changed = false;
    if lot.held > 0 {
        let amount = on_book(lot, |b| b.mature())?;
        desk.note_plain("defects_over", lot.id, &me, &[amount]);
        changed = true;
    }
    Ok(close_if_empty(desk, lot) || changed)
}

/// Ends a lot for good once its defects period is over and nothing is left in it.
pub fn close_if_empty(desk: &mut Desk, lot: &mut Lot) -> bool {
    let empty = lot.held == 0 && lot.reserved == 0 && lot.due == 0;
    if lot.status != LotStatus::Defects || desk.now < lot.defects_end || !empty {
        return false;
    }
    lot.status = LotStatus::Closed;
    let me = desk.me.clone();
    desk.note_plain("closed", lot.id, &me, &[]);
    true
}

/// The lot as it is now.
pub fn lot(desk: &mut Desk, id: u32) -> Result<Lot, Error> {
    let mut lot = desk.lot(id)?;
    if !accepted(&lot) {
        return Ok(lot);
    }
    let decided = cases(desk, &mut lot)?;
    let done = completion_by_time(desk, &mut lot)?;
    let over = defects_over(desk, &mut lot)?;
    if decided || done || over {
        desk.put_lot(&lot);
    }
    Ok(lot)
}
