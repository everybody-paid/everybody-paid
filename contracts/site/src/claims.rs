//! Claims against money that is held: open, answer, withdraw, decide.

use soroban_sdk::{Address, BytesN, Env};

use crate::{
    desk::{self, Desk},
    error::Error,
    limits, money, settle,
    types::{Case, CaseKind, CaseStatus, Lot},
};

/// Puts a new case on a lot. A question about completion goes to the adjudicators at once.
pub fn new_case(
    desk: &mut Desk,
    lot: &mut Lot,
    kind: CaseKind,
    by: &Address,
    amount: i128,
    doc: &BytesN<32>,
) -> Result<u32, Error> {
    if lot.open_cases.len() >= limits::MAX_OPEN_CASES {
        return Err(Error::CaseAlreadyOpen);
    }
    desk.state.cases = desk.state.cases.checked_add(1).ok_or(Error::CaseAlreadyOpen)?;
    let id = desk.state.cases;
    let contested = kind == CaseKind::Completion;
    let case = Case {
        id,
        lot: lot.id,
        kind,
        status: if contested { CaseStatus::Contested } else { CaseStatus::Waiting },
        by: by.clone(),
        amount,
        awarded: 0,
        opened_at: desk.now,
        contested_at: if contested { desk.now } else { 0 },
        doc: doc.clone(),
        by_client: kind == CaseKind::Claim && *by == desk.client,
        before_completion: !settle::completed(lot),
    };
    lot.open_cases.push_back(id);
    desk.put_case(&case);
    Ok(id)
}

/// The adjudicator whose turn it is. The settling before has let the case lapse if all had theirs.
pub fn in_charge(desk: &Desk, case: &Case) -> Result<Address, Error> {
    let turn = desk
        .now
        .saturating_sub(case.contested_at)
        .checked_div(desk.terms.periods.decide)
        .ok_or(Error::BadTerms)?;
    let turn = u32::try_from(turn).map_err(|_| Error::TooLate)?;
    desk.terms.adjudicators.get(turn).ok_or(Error::TooLate)
}

/// The claim and its lot, both as they are now.
fn settled(desk: &mut Desk, case_id: u32) -> Result<(Lot, Case), Error> {
    let lot_id = desk.case(case_id)?.lot;
    let lot = settle::lot(desk, lot_id)?;
    let case = desk.case(case_id)?;
    if case.kind != CaseKind::Claim {
        return Err(Error::WrongStatus);
    }
    Ok((lot, case))
}

pub fn open(e: &Env, id: u32, by: Address, amount: i128, doc: BytesN<32>) -> Result<u32, Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    if by != desk.client && by != lot.payer {
        return Err(Error::NotAParty);
    }
    by.require_auth();
    settle::require_running(&lot, desk.now)?;
    if amount <= 0 {
        return Err(Error::BadAmount);
    }
    let by_client = by == desk.client;
    // Below the top the client's security is only what came down from above, and only with his approval.
    let mut reach = lot.held;
    if by_client && lot.parent.is_some() {
        if !lot.approved {
            return Err(Error::NotAParty);
        }
        let came_down = lot.from_above - lot.returned_above - lot.to_client;
        reach = reach.min(came_down.max(0));
    }
    if amount > reach {
        return Err(Error::MoreThanHeld);
    }
    for open in lot.open_cases.iter() {
        let case = desk.case(open)?;
        if case.kind == CaseKind::Claim && case.by_client == by_client {
            return Err(Error::CaseAlreadyOpen);
        }
    }
    settle::on_book(&mut lot, |b| b.reserve(amount))?;
    let case = new_case(&mut desk, &mut lot, CaseKind::Claim, &by, amount, &doc)?;
    desk.note("claimed", id, &by, &[i128::from(case), amount], &doc);
    desk.put_lot(&lot);
    desk.save();
    Ok(case)
}

/// The payee accepts a part, which goes back at once. The rest goes to the adjudicators.
pub fn answer(e: &Env, case_id: u32, accept: i128, doc: BytesN<32>) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let (mut lot, mut case) = settled(&mut desk, case_id)?;
    lot.terms.payee.require_auth();
    match case.status {
        CaseStatus::Waiting => {}
        CaseStatus::Contested => return Err(Error::TooLate),
        _ => return Err(Error::WrongStatus),
    }
    if accept < 0 || accept > case.amount {
        return Err(Error::BadAmount);
    }
    let rest = case.amount - accept;
    case.awarded += accept;
    case.amount = rest;
    if rest == 0 {
        settle::close_case(&mut lot, &mut case, CaseStatus::Settled);
    } else {
        case.status = CaseStatus::Contested;
        case.contested_at = desk.now;
    }
    desk.put_case(&case);
    let numbers = [i128::from(case_id), accept, rest];
    desk.note("answered", lot.id, &lot.terms.payee, &numbers, &doc);
    desk.put_lot(&lot);
    if accept > 0 {
        money::send_back(&mut desk, &mut lot, accept, case.by_client, money::Way::Award)?;
    }
    desk.save();
    Ok(())
}

pub fn withdraw(e: &Env, case_id: u32) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let (mut lot, mut case) = settled(&mut desk, case_id)?;
    let claimant = if case.by_client { desk.client.clone() } else { lot.payer.clone() };
    claimant.require_auth();
    if !matches!(case.status, CaseStatus::Waiting | CaseStatus::Contested) {
        return Err(Error::WrongStatus);
    }
    let amount = case.amount;
    settle::free(&desk, &mut lot, amount, case.before_completion)?;
    case.amount = 0;
    settle::close_case(&mut lot, &mut case, CaseStatus::Withdrawn);
    desk.put_case(&case);
    desk.note_plain("claim_withdrawn", lot.id, &claimant, &[i128::from(case_id), amount]);
    desk.put_lot(&lot);
    desk.save();
    Ok(())
}

/// The adjudicator in charge awards a part, never more than was claimed. The rest is free again.
pub fn decide(e: &Env, case_id: u32, award: i128, doc: BytesN<32>) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let (mut lot, mut case) = settled(&mut desk, case_id)?;
    if case.status != CaseStatus::Contested {
        return Err(Error::WrongStatus);
    }
    let judge = in_charge(&desk, &case)?;
    // Whoever put this client in place does not get to hand him money.
    if case.by_client && desk::proposed_client(e).as_ref() == Some(&judge) {
        return Err(Error::NotAParty);
    }
    judge.require_auth();
    if award < 0 || award > case.amount {
        return Err(Error::BadAmount);
    }
    let rest = case.amount - award;
    case.awarded += award;
    case.amount = 0;
    settle::close_case(&mut lot, &mut case, CaseStatus::Settled);
    desk.put_case(&case);
    desk.note("claim_decided", lot.id, &judge, &[i128::from(case_id), award, rest], &doc);
    if rest > 0 {
        settle::free(&desk, &mut lot, rest, case.before_completion)?;
    }
    desk.put_lot(&lot);
    if award > 0 {
        money::send_back(&mut desk, &mut lot, award, case.by_client, money::Way::Award)?;
    }
    desk.save();
    Ok(())
}
