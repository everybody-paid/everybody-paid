//! Changes that need more than one party: a later long stop date, another certifier, and new
//! addresses for a payee or a client who has lost the key. No adjudicator can make such a change
//! alone, a newer proposal ends the older one, and every proposal runs out.

use soroban_sdk::{vec, xdr::ToXdr, Address, BytesN, Env, Vec};

use crate::{
    applications,
    desk::{self, Desk},
    error::Error,
    limits, record, settle,
    types::{Change, Key, Lot, LotStatus, Proposal, ProposalStatus},
};

/// Whether the change still makes sense. Returns the lot it is about.
fn check(desk: &mut Desk, change: &Change) -> Result<Option<Lot>, Error> {
    match change {
        Change::LongStop(id, at) => {
            let lot = open_lot(desk, *id)?;
            if *at <= lot.terms.long_stop || *at > desk.now.saturating_add(limits::MAX_LONG_STOP_AHEAD) {
                return Err(Error::BadLotTerms);
            }
            Ok(Some(lot))
        }
        Change::Certifier(id, certifier) => {
            let lot = open_lot(desk, *id)?;
            if *certifier == lot.payer || *certifier == lot.terms.payee {
                return Err(Error::SameParty);
            }
            if desk.terms.adjudicators.contains(certifier) {
                return Err(Error::SameParty);
            }
            if *certifier == desk.me || *certifier == lot.terms.certifier {
                return Err(Error::BadLotTerms);
            }
            Ok(Some(lot))
        }
        Change::Payee(id, payee) => {
            let lot = settle::lot(desk, *id)?;
            if !settle::accepted(&lot) {
                return Err(Error::WrongStatus);
            }
            if *payee == lot.payer || *payee == lot.terms.certifier || *payee == desk.client {
                return Err(Error::SameParty);
            }
            if desk.terms.adjudicators.contains(payee) {
                return Err(Error::SameParty);
            }
            if *payee == desk.me || *payee == lot.terms.payee {
                return Err(Error::BadLotTerms);
            }
            Ok(Some(lot))
        }
        Change::Client(client) => {
            // A new client is a new key of the client, never a company whose money is on the site.
            if desk.terms.adjudicators.contains(client) || desk::is_company(&desk.e, client) {
                return Err(Error::SameParty);
            }
            if *client == desk.me || *client == desk.client {
                return Err(Error::BadTerms);
            }
            Ok(None)
        }
        Change::Vault(..) => Err(Error::VaultOff),
    }
}

/// A lot whose work is not completed yet.
fn open_lot(desk: &mut Desk, id: u32) -> Result<Lot, Error> {
    let lot = settle::lot(desk, id)?;
    match lot.status {
        LotStatus::Open | LotStatus::Applied => Ok(lot),
        _ => Err(Error::WrongStatus),
    }
}

/// Who has to agree to a change of the terms of a lot: payer, payee and, below another, the client.
fn parties(desk: &Desk, lot: &Lot) -> Vec<Address> {
    let mut all = vec![&desk.e, lot.payer.clone(), lot.terms.payee.clone()];
    if lot.approved && lot.parent.is_some() {
        all.push_back(desk.client.clone());
    }
    all
}

/// Whether `by` may add his signature to this change.
fn may_agree(desk: &Desk, change: &Change, lot: &Option<Lot>, by: &Address) -> bool {
    match (change, lot) {
        (Change::LongStop(..) | Change::Certifier(..), Some(lot)) => parties(desk, lot).contains(by),
        (Change::Payee(..), Some(lot)) => *by == lot.payer || (lot.approved && *by == desk.client),
        (Change::Client(_), _) => desk::is_company(&desk.e, by),
        _ => false,
    }
}

/// Whether the signatures and the time that a change needs are there.
fn ready(desk: &Desk, proposal: &Proposal, lot: &Option<Lot>) -> bool {
    let waited = desk.now >= proposal.proposed_at.saturating_add(desk.terms.periods.object);
    let signed = |who: &Address| proposal.agreed.contains(who);
    match (&proposal.change, lot) {
        (Change::LongStop(..) | Change::Certifier(..), Some(lot)) => {
            parties(desk, lot).iter().all(|party| signed(&party))
        }
        (Change::Payee(..), Some(lot)) => {
            waited && (signed(&lot.payer) || (lot.approved && signed(&desk.client)))
        }
        (Change::Client(_), _) => waited && proposal.agreed.iter().any(|who| desk::is_company(&desk.e, &who)),
        _ => false,
    }
}

/// An open proposal that has not run out: it lives for twice the time to object.
fn open_proposal(desk: &Desk, id: u32) -> Result<Proposal, Error> {
    let proposal = desk::read_proposal(&desk.e, id)?;
    if proposal.status != ProposalStatus::Open {
        return Err(Error::WrongStatus);
    }
    let lives = desk.terms.periods.object.saturating_mul(2);
    if desk.now >= proposal.proposed_at.saturating_add(lives) {
        return Err(Error::TooLate);
    }
    Ok(proposal)
}

fn lot_of(change: &Change) -> u32 {
    match change {
        Change::LongStop(id, _) | Change::Certifier(id, _) | Change::Payee(id, _) | Change::Vault(id, _) => {
            *id
        }
        Change::Client(_) => 0,
    }
}

/// Ends the open proposal of the same kind about the same lot, and remembers the new one.
fn replace_older(desk: &Desk, change: &Change, id: u32) -> Result<(), Error> {
    let kind = match change {
        Change::LongStop(..) => 0,
        Change::Certifier(..) => 1,
        Change::Payee(..) => 2,
        Change::Client(_) => 3,
        Change::Vault(..) => 4,
    };
    let key = Key::Newest(kind, lot_of(change));
    let store = desk.e.storage().persistent();
    if let Some(older) = store.get::<Key, u32>(&key) {
        let mut older = desk::read_proposal(&desk.e, older)?;
        if older.status == ProposalStatus::Open {
            older.status = ProposalStatus::Replaced;
            desk.put_proposal(&older);
        }
    }
    store.set(&key, &id);
    store.extend_ttl(&key, limits::TTL_THRESHOLD, limits::TTL_EXTEND_TO);
    Ok(())
}

pub fn propose(e: &Env, by: Address, change: Change, doc: BytesN<32>) -> Result<u32, Error> {
    let mut desk = Desk::open(e);
    by.require_auth();
    let lot = check(&mut desk, &change)?;
    let allowed = match change {
        Change::LongStop(..) | Change::Certifier(..) => {
            lot.as_ref().is_some_and(|l| by == l.payer || by == l.terms.payee)
        }
        _ => desk.terms.adjudicators.contains(&by),
    };
    if !allowed {
        return Err(Error::NotAParty);
    }
    desk.state.changes = desk.state.changes.checked_add(1).ok_or(Error::WrongStatus)?;
    let id = desk.state.changes;
    let number = lot_of(&change);
    replace_older(&desk, &change, id)?;
    record::Asked { id, change: change.clone() }.publish(e);
    let proposal = Proposal {
        id,
        change,
        by: by.clone(),
        proposed_at: desk.now,
        agreed: vec![e, by.clone()],
        status: ProposalStatus::Open,
    };
    desk.note("change_proposed", number, &by, &[i128::from(id)], &doc);
    desk.put_proposal(&proposal);
    desk.save();
    Ok(id)
}

pub fn agree(e: &Env, by: Address, id: u32) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut proposal = open_proposal(&desk, id)?;
    by.require_auth();
    let lot = check(&mut desk, &proposal.change)?;
    if !may_agree(&desk, &proposal.change, &lot, &by) {
        return Err(Error::NotAParty);
    }
    if proposal.agreed.contains(&by) {
        return Err(Error::WrongStatus);
    }
    proposal.agreed.push_back(by.clone());
    desk.note_plain("change_agreed", lot_of(&proposal.change), &by, &[i128::from(id)]);
    desk.put_proposal(&proposal);
    desk.save();
    Ok(())
}

/// The one who is to be replaced says no, which shows that the key is not lost. A new client can also
/// be refused by any company of the site: it is their money that he could claim.
pub fn object(e: &Env, by: Address, id: u32) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut proposal = open_proposal(&desk, id)?;
    by.require_auth();
    let concerned = match &proposal.change {
        Change::Payee(lot, _) => by == desk.lot(*lot)?.terms.payee,
        Change::Client(_) => by == desk.client || desk::is_company(e, &by),
        _ => return Err(Error::WrongStatus),
    };
    if !concerned {
        return Err(Error::NotAParty);
    }
    if desk.now >= proposal.proposed_at.saturating_add(desk.terms.periods.object) {
        return Err(Error::TooLate);
    }
    proposal.status = ProposalStatus::Objected;
    desk.note_plain("change_objected", lot_of(&proposal.change), &by, &[i128::from(id)]);
    desk.put_proposal(&proposal);
    desk.save();
    Ok(())
}

/// Anybody may call, once the signatures are there and, for a new address, the time to object is over.
pub fn execute(e: &Env, id: u32) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let mut proposal = open_proposal(&desk, id)?;
    let lot = check(&mut desk, &proposal.change)?;
    if !ready(&desk, &proposal, &lot) {
        return Err(Error::TooEarly);
    }
    let number = lot_of(&proposal.change);
    match (&proposal.change, lot) {
        (Change::LongStop(_, at), Some(mut lot)) => {
            lot.terms.long_stop = *at;
            desk.put_lot(&lot);
        }
        (Change::Certifier(_, certifier), Some(mut lot)) => {
            lot.terms.certifier = certifier.clone();
            // The new certifier gets the whole period for a report that is waiting.
            if lot.status == LotStatus::Applied {
                lot.applied_at = desk.now;
            }
            desk.put_lot(&lot);
        }
        (Change::Payee(_, payee), Some(mut lot)) => {
            lot.terms.payee = payee.clone();
            lot.payout = payee.clone();
            desk::mark_company(e, payee);
            // What the old key asked for is not paid: the new one applies again.
            applications::drop_of(&mut desk, &lot)?;
            desk.put_lot(&lot);
        }
        (Change::Client(client), _) => {
            desk.client = client.clone();
            e.storage().instance().set(&Key::ProposedClient, &proposal.by);
        }
        _ => return Err(Error::WrongStatus),
    }
    proposal.status = ProposalStatus::Done;
    let me = desk.me.clone();
    // The record covers what was changed, not only that something was.
    let what = e.crypto().sha256(&proposal.change.clone().to_xdr(e)).into();
    desk.note("change_done", number, &me, &[i128::from(id)], &what);
    desk.put_proposal(&proposal);
    desk.save();
    Ok(())
}
