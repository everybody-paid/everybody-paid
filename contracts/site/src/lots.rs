//! Contracts on the site: offer, withdraw, accept, approve.

use soroban_sdk::{Address, Env, Vec};

use crate::{
    desk::{self, Desk},
    error::Error,
    limits, record, settle,
    types::{Lot, LotStatus, LotTerms},
};

fn terms_fit(desk: &Desk, payer: &Address, terms: &LotTerms) -> Result<(), Error> {
    let LotTerms { payee, certifier, .. } = terms;
    if payee == payer || certifier == payer || certifier == payee {
        return Err(Error::SameParty);
    }
    let judges = &desk.terms.adjudicators;
    if judges.contains(payee) || judges.contains(certifier) || *payee == desk.client {
        return Err(Error::SameParty);
    }
    let sound = *payee != desk.me
        && *certifier != desk.me
        && (1..=limits::MAX_TITLE_BYTES).contains(&terms.label.len())
        && (1..=limits::MAX_RATE_BPS).contains(&terms.rate_bps)
        && i128::from(terms.first_bps) <= limits::BPS
        && terms.defects <= limits::MAX_DEFECTS
        && terms.long_stop > desk.now
        && terms.long_stop <= desk.now.saturating_add(limits::MAX_LONG_STOP_AHEAD);
    if sound {
        Ok(())
    } else {
        Err(Error::BadLotTerms)
    }
}

pub fn offer(e: &Env, parent: Option<u32>, terms: LotTerms) -> Result<u32, Error> {
    let mut desk = Desk::open(e);
    let (payer, depth) = match parent {
        None => (desk.client.clone(), 0),
        Some(id) => {
            let above = settle::lot(&mut desk, id)?;
            settle::require_running(&above, desk.now)?;
            (above.terms.payee, above.depth + 1)
        }
    };
    payer.require_auth();
    if depth >= limits::MAX_DEPTH {
        return Err(Error::TooDeep);
    }
    let places = match parent {
        None => limits::MAX_LOTS,
        Some(_) => limits::MAX_LOTS - limits::CLIENT_PLACES,
    };
    if desk.state.lots >= places {
        return Err(Error::TooManyLots);
    }
    terms_fit(&desk, &payer, &terms)?;

    desk.state.lots += 1;
    let id = desk.state.lots;
    let amounts = [
        i128::from(terms.rate_bps),
        i128::from(terms.first_bps),
        i128::from(terms.defects),
        i128::from(terms.long_stop),
    ];
    let lot = Lot {
        id,
        parent,
        depth,
        payer: payer.clone(),
        payout: terms.payee.clone(),
        status: LotStatus::Offered,
        approved: parent.is_none(),
        invoices: 0,
        applied_at: 0,
        completed_at: 0,
        defects_end: 0,
        held: 0,
        reserved: 0,
        due: 0,
        paid_in: 0,
        from_above: 0,
        gains: 0,
        passed_down: 0,
        released: 0,
        awarded: 0,
        refunded: 0,
        returned_above: 0,
        shares: 0,
        limit: 0,
        to_client: 0,
        open_cases: Vec::new(e),
        terms,
    };
    record::Offer { lot: id, parent, terms: lot.terms.clone() }.publish(e);
    desk.note("lot_offered", id, &payer, &amounts, &lot.terms.deed);
    desk.put_lot(&lot);
    desk.save();
    Ok(id)
}

pub fn withdraw(e: &Env, id: u32) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut lot = desk.lot(id)?;
    lot.payer.require_auth();
    if lot.status != LotStatus::Offered {
        return Err(Error::WrongStatus);
    }
    lot.status = LotStatus::Withdrawn;
    desk.note_plain("offer_withdrawn", id, &lot.payer, &[]);
    desk.put_lot(&lot);
    desk.save();
    Ok(())
}

pub fn accept(e: &Env, id: u32, payout: Address) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut lot = desk.lot(id)?;
    lot.terms.payee.require_auth();
    if lot.status != LotStatus::Offered {
        return Err(Error::WrongStatus);
    }
    if desk.now >= lot.terms.long_stop {
        return Err(Error::TooLate);
    }
    // The offer may have waited while its payee became the client.
    if lot.terms.payee == desk.client {
        return Err(Error::SameParty);
    }
    if payout == desk.me {
        return Err(Error::BadLotTerms);
    }
    record::Payout { lot: id, to: payout.clone() }.publish(e);
    lot.payout = payout;
    lot.status = LotStatus::Open;
    desk::mark_company(e, &lot.terms.payee);
    desk.note("lot_accepted", id, &lot.terms.payee, &[], &lot.terms.deed);
    desk.put_lot(&lot);
    desk.save();
    Ok(())
}

/// The client agrees that this lot may be fed from the money held for the lot above it, up to `limit`
/// in all. Its defects period must not be shorter than the one above: the client's security that moves
/// down stays reachable at least as long, counted from its own completion.
pub fn approve(e: &Env, id: u32, limit: i128) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut lot = settle::lot(&mut desk, id)?;
    desk.client.require_auth();
    let Some(parent) = lot.parent else {
        return Err(Error::WrongStatus);
    };
    if lot.approved || matches!(lot.status, LotStatus::Withdrawn | LotStatus::Closed) {
        return Err(Error::WrongStatus);
    }
    let above = desk.lot(parent)?;
    if !above.approved {
        return Err(Error::WrongStatus);
    }
    if above.terms.certifier != lot.terms.certifier {
        return Err(Error::CertifierNotShared);
    }
    if limit <= 0 || limit > limits::MAX_GROSS {
        return Err(Error::BadAmount);
    }
    if lot.terms.defects < above.terms.defects {
        return Err(Error::BadLotTerms);
    }
    lot.approved = true;
    lot.limit = limit;
    let client = desk.client.clone();
    desk.note_plain("lot_approved", id, &client, &[limit]);
    desk.put_lot(&lot);
    desk.save();
    Ok(())
}
