//! Is the work finished: report, certificate, rejection, and the question to the adjudicators.

use soroban_sdk::{BytesN, Env};

use crate::{
    claims,
    desk::Desk,
    error::Error,
    money, settle,
    types::{CaseKind, CaseStatus, LotStatus},
};

pub fn apply(e: &Env, id: u32, doc: BytesN<32>) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    lot.terms.payee.require_auth();
    if lot.status != LotStatus::Open {
        return Err(Error::WrongStatus);
    }
    lot.status = LotStatus::Applied;
    lot.applied_at = desk.now;
    let deadline = desk.now.saturating_add(desk.terms.periods.certify);
    desk.note("completion_applied", id, &lot.terms.payee, &[i128::from(deadline)], &doc);
    desk.put_lot(&lot);
    desk.save();
    Ok(())
}

pub fn certify(e: &Env, id: u32, doc: BytesN<32>) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    lot.terms.certifier.require_auth();
    if !matches!(lot.status, LotStatus::Open | LotStatus::Applied) {
        return Err(Error::WrongStatus);
    }
    let now = desk.now;
    let first = settle::complete(&mut desk, &mut lot, now)?;
    desk.note("certified", id, &lot.terms.certifier, &[first], &doc);
    desk.put_lot(&lot);
    money::try_pay(&mut desk, &mut lot)?;
    desk.save();
    Ok(())
}

pub fn reject(e: &Env, id: u32, doc: BytesN<32>) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    lot.terms.certifier.require_auth();
    match lot.status {
        LotStatus::Applied => {}
        LotStatus::Defects => return Err(Error::TooLate),
        _ => return Err(Error::WrongStatus),
    }
    lot.status = LotStatus::Open;
    desk.note("rejected", id, &lot.terms.certifier, &[], &doc);
    desk.put_lot(&lot);
    desk.save();
    Ok(())
}

pub fn contest(e: &Env, id: u32, doc: BytesN<32>) -> Result<u32, Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    lot.terms.payee.require_auth();
    // `applied_at` stays after a rejection: a lot that is open and has it was rejected.
    if lot.status != LotStatus::Open || lot.applied_at == 0 {
        return Err(Error::WrongStatus);
    }
    for open in lot.open_cases.iter() {
        if desk.case(open)?.kind == CaseKind::Completion {
            return Err(Error::CaseAlreadyOpen);
        }
    }
    let payee = lot.terms.payee.clone();
    let case = claims::new_case(&mut desk, &mut lot, CaseKind::Completion, &payee, 0, &doc)?;
    desk.note("rejection_contested", id, &payee, &[i128::from(case)], &doc);
    desk.put_lot(&lot);
    desk.save();
    Ok(case)
}

pub fn decide(e: &Env, case_id: u32, complete: bool, doc: BytesN<32>) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let lot_id = desk.case(case_id)?.lot;
    let mut lot = settle::lot(&mut desk, lot_id)?;
    let mut case = desk.case(case_id)?;
    if case.kind != CaseKind::Completion || case.status != CaseStatus::Contested {
        return Err(Error::WrongStatus);
    }
    let judge = claims::in_charge(&desk, &case)?;
    judge.require_auth();
    settle::close_case(&mut lot, &mut case, CaseStatus::Settled);
    desk.put_case(&case);
    let numbers = [i128::from(case_id), i128::from(complete)];
    desk.note("completion_decided", lot_id, &judge, &numbers, &doc);
    if complete {
        let now = desk.now;
        settle::complete(&mut desk, &mut lot, now)?;
        desk.put_lot(&lot);
        money::try_pay(&mut desk, &mut lot)?;
    } else {
        desk.put_lot(&lot);
    }
    desk.save();
    Ok(())
}
