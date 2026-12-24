//! Applications for payment: a payee states what he asks for, the shares of the companies directly below
//! inside it, and signs. Nothing moves here; `chain` pays.

use soroban_sdk::{contracttype, xdr::ToXdr, Address, BytesN, Env, Vec};

use holdback_books as books;

use crate::{
    desk::{self, Desk},
    error::Error,
    limits, record, settle,
    types::{Application, ApplicationRequest, Key, Lot},
};

pub fn read(e: &Env, lot: u32) -> Option<Application> {
    e.storage().persistent().get(&Key::App(lot))
}

pub fn write(e: &Env, lot: u32, app: &Application) {
    let key = Key::App(lot);
    e.storage().persistent().set(&key, app);
    desk::keep(e, &key);
}

pub fn asking(e: &Env, lot: u32) -> Vec<u32> {
    e.storage().persistent().get(&Key::Asking(lot)).unwrap_or_else(|| Vec::new(e))
}

/// The application of a lot, if it is waiting to be paid.
pub fn waiting_on(desk: &Desk, lot: &Lot) -> Option<Application> {
    read(&desk.e, lot.id).filter(|app| {
        app.open && lot.invoices.checked_add(1) == Some(app.number) && desk.now < app.valid_until
    })
}

pub fn waiting(desk: &mut Desk, id: u32) -> Result<Option<(Lot, Application)>, Error> {
    let lot = desk.lot(id)?;
    Ok(waiting_on(desk, &lot).map(|app| (lot, app)))
}

/// Inside the waiting application of the lot above: then it can neither change nor be paid from the side.
pub fn locked(desk: &mut Desk, lot: &Lot) -> Result<bool, Error> {
    let Some(parent) = lot.parent else {
        return Ok(false);
    };
    let above = waiting(desk, parent)?;
    Ok(above.is_some_and(|(_, app)| app.shares.iter().any(|(below, _)| below == lot.id)))
}

/// Every company below that is waiting is either included, exactly as it signed, or left out on record.
/// Returns what the shares add up to and how many companies the application then covers.
fn below(desk: &mut Desk, id: u32, request: &ApplicationRequest) -> Result<(i128, u32), Error> {
    let (shares, left_out) = (&request.shares, &request.left_out);
    let mut waiting_below = 0u32;
    for other in asking(&desk.e, id).iter() {
        if waiting(desk, other)?.is_none() {
            continue;
        }
        waiting_below += 1;
        if !shares.iter().any(|(lot, _)| lot == other) && !left_out.contains(other) {
            return Err(Error::NotAccounted);
        }
    }
    // All waiting ones are named above, so an equal count also means no stranger and no double.
    if shares.len().saturating_add(left_out.len()) != waiting_below {
        return Err(Error::ApplicationChanged);
    }
    let (mut inside, mut count) = (0i128, 1u32);
    for (lot, digest) in shares.iter() {
        let share = settle::lot(desk, lot)?;
        let app = waiting_on(desk, &share).ok_or(Error::ApplicationChanged)?;
        if share.parent != Some(id) || app.digest != digest {
            return Err(Error::ApplicationChanged);
        }
        settle::require_running(&share, desk.now)?;
        if request.valid_until > app.valid_until {
            return Err(Error::TooLate);
        }
        inside = inside.checked_add(app.gross).ok_or(Error::BadAmount)?;
        count = count.saturating_add(app.count);
    }
    Ok((inside, count))
}

/// The list of the lot above, without what no longer waits, with this lot.
fn join(desk: &mut Desk, parent: u32, id: u32) -> Result<(), Error> {
    let mut list = Vec::new(&desk.e);
    for other in asking(&desk.e, parent).iter() {
        if other != id && waiting(desk, other)?.is_some() {
            list.push_back(other);
        }
    }
    list.push_back(id);
    if list.len() > limits::MAX_ASKING {
        return Err(Error::TooManyShares);
    }
    let key = Key::Asking(parent);
    desk.e.storage().persistent().set(&key, &list);
    desk::keep(&desk.e, &key);
    Ok(())
}

#[contracttype]
#[derive(Clone)]
struct Signed {
    site: Address,
    lot: u32,
    number: u32,
    count: u32,
    request: ApplicationRequest,
}

pub fn apply(e: &Env, id: u32, request: ApplicationRequest) -> Result<BytesN<32>, Error> {
    let mut desk = Desk::open(e);
    let lot = settle::lot(&mut desk, id)?;
    lot.terms.payee.require_auth();
    settle::require_running(&lot, desk.now)?;
    if locked(&mut desk, &lot)? {
        return Err(Error::Included);
    }
    let number = lot.invoices.checked_add(1).ok_or(Error::WrongInvoiceNumber)?;
    let (gross, least) = (request.gross, request.least);
    let fee_fits = i128::from(request.early_fee_bps) < limits::BPS;
    if gross <= 0 || gross > limits::MAX_GROSS || least < 0 || least > gross || !fee_fits {
        return Err(Error::BadAmount);
    }
    let rate = books::invoice_rate(lot.terms.rate_bps, lot.terms.first_bps, settle::completed(&lot))
        .map_err(settle::refused)?;
    if rate > 0 && books::part(gross, rate).map_err(settle::refused)? == 0 {
        return Err(Error::AmountTooSmall);
    }
    let latest = desk.now.saturating_add(limits::MAX_APPLICATION);
    if request.valid_until <= desk.now || request.valid_until > latest {
        return Err(Error::TooLate);
    }
    let (inside, count) = below(&mut desk, id, &request)?;
    if inside > gross {
        return Err(Error::SharesExceed);
    }
    if count > limits::MAX_SHARES {
        return Err(Error::TooManyShares);
    }
    // Somebody may already have paid this number early: he keeps it, and it may not shrink.
    let (sold_to, bought) = match read(e, id) {
        Some(old) if old.number == number && old.sold_to.is_some() => {
            if least < old.bought {
                return Err(Error::Sold);
            }
            (old.sold_to, old.bought)
        }
        _ => (None, 0),
    };
    let signed = Signed { site: desk.me.clone(), lot: id, number, count, request: request.clone() };
    let digest: BytesN<32> = e.crypto().sha256(&signed.to_xdr(e)).into();
    let ApplicationRequest { early_fee_bps, valid_until, shares, left_out, doc, .. } = request;
    let app = Application {
        number,
        gross,
        least,
        early_fee_bps,
        valid_until,
        shares,
        left_out,
        count,
        doc,
        digest: digest.clone(),
        open: true,
        sold_to,
        bought,
    };
    if let Some(parent) = lot.parent {
        join(&mut desk, parent, id)?;
    }
    write(e, id, &app);
    record::Submitted { lot: id, application: app.clone() }.publish(e);
    // The fee and the last day are in the event `application`, which the digest covers.
    let mut amounts = Vec::from_array(e, [i128::from(number), gross, least, i128::from(count)]);
    for left in app.left_out.iter() {
        amounts.push_back(i128::from(left));
    }
    desk.note_list("applied", id, &lot.terms.payee, amounts, &digest);
    desk.save();
    Ok(digest)
}

/// Takes the application off and writes it down.
fn close(desk: &mut Desk, lot: u32, mut app: Application, kind: &str, by: &Address, doc: &BytesN<32>) {
    app.open = false;
    write(&desk.e, lot, &app);
    desk.note(kind, lot, by, &[i128::from(app.number)], doc);
}

pub fn withdraw(e: &Env, id: u32) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let lot = settle::lot(&mut desk, id)?;
    lot.terms.payee.require_auth();
    let app = waiting_on(&desk, &lot).ok_or(Error::NoApplication)?;
    if locked(&mut desk, &lot)? {
        return Err(Error::Included);
    }
    if app.sold_to.is_some() {
        return Err(Error::Sold);
    }
    let none = BytesN::from_array(e, &[0; 32]);
    close(&mut desk, id, app, "application_withdrawn", &lot.terms.payee, &none);
    desk.save();
    Ok(())
}

/// The payer sends it back, `doc` saying why.
pub fn give_back(e: &Env, id: u32, doc: BytesN<32>) -> Result<(), Error> {
    let mut desk = Desk::open(e);
    let lot = settle::lot(&mut desk, id)?;
    lot.payer.require_auth();
    let app = waiting_on(&desk, &lot).ok_or(Error::NoApplication)?;
    if locked(&mut desk, &lot)? {
        return Err(Error::Included);
    }
    close(&mut desk, id, app, "application_returned", &lot.payer, &doc);
    desk.save();
    Ok(())
}

/// The payee of the lot is being replaced.
pub fn drop_of(desk: &mut Desk, lot: &Lot) -> Result<(), Error> {
    if let Some(app) = waiting_on(desk, lot) {
        let (me, none) = (desk.me.clone(), BytesN::from_array(&desk.e, &[0; 32]));
        close(desk, lot.id, app, "application_withdrawn", &me, &none);
    }
    Ok(())
}
