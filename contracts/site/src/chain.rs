//! One press pays the whole chain: the payer of the top application transfers once, every company below
//! is paid its net amount out of that, and every holdback is booked under its own lot.

use holdback_books as books;
use soroban_sdk::{BytesN, Env, Vec};

use crate::{
    applications,
    desk::Desk,
    error::Error,
    money, settle,
    types::{Paid, Share},
};

/// What became of the payee's part, the sixth number of a company's group in the entry `chain_paid`.
/// The seventh is what a buyer of the invoice took first.
const WAITS: i128 = 0;
const SENT: i128 = 1;

/// Books one application and, after it, those inside it, in the order listed. Both the quote and the
/// payment run this, so what is shown is what happens.
fn walk(desk: &mut Desk, id: u32, digest: &BytesN<32>, lines: &mut Vec<Share>) -> Result<Share, Error> {
    let mut lot = settle::lot(desk, id)?;
    settle::require_running(&lot, desk.now)?;
    let app = applications::waiting_on(desk, &lot)
        .filter(|app| app.digest == *digest)
        .ok_or(Error::ApplicationChanged)?;
    let rate = books::invoice_rate(lot.terms.rate_bps, lot.terms.first_bps, settle::completed(&lot))
        .map_err(settle::refused)?;
    let holdback = books::part(app.gross, rate).map_err(settle::refused)?;
    if holdback == 0 && rate > 0 {
        return Err(Error::AmountTooSmall);
    }
    let (from_above, from_payer) = money::hold(desk, &mut lot, holdback)?;
    lot.invoices = app.number;
    desk.state.owed = desk.state.owed.checked_add(from_payer).ok_or(Error::BadAmount)?;
    desk.put_lot(&lot);

    let at = lines.len();
    let mut line = Share { lot: id, gross: app.gross, holdback, from_above, cash: 0 };
    lines.push_back(line.clone());
    let (mut inside, mut returned) = (0i128, 0i128);
    for (share, signed) in app.shares.iter() {
        let below = walk(desk, share, &signed, lines)?;
        inside = inside.checked_add(below.gross).ok_or(Error::BadAmount)?;
        returned = returned.checked_add(below.from_above).ok_or(Error::BadAmount)?;
    }
    // What the lots below took out of this lot's holdback is not paid twice: it comes back as cash.
    line.cash = app.gross - inside - holdback + returned;
    if line.cash < app.least {
        return Err(Error::LessThanSigned);
    }
    lines.set(at, line.clone());
    Ok(line)
}

pub fn quote(e: &Env, id: u32) -> Result<Vec<Share>, Error> {
    let mut desk = Desk::peek(e);
    let (_, app) = applications::waiting(&mut desk, id)?.ok_or(Error::NoApplication)?;
    let mut lines = Vec::new(e);
    walk(&mut desk, id, &app.digest, &mut lines)?;
    Ok(lines)
}

pub fn pay(e: &Env, id: u32, digest: BytesN<32>) -> Result<Paid, Error> {
    let mut desk = Desk::open(e);
    let (lot, app) = applications::waiting(&mut desk, id)?.ok_or(Error::NoApplication)?;
    let payer = lot.payer.clone();
    payer.require_auth();
    // Inside the application above: paying it from here would block the payment that lists it.
    if applications::locked(&mut desk, &lot)? {
        return Err(Error::Included);
    }
    if app.digest != digest {
        return Err(Error::ApplicationChanged);
    }
    let mut lines = Vec::new(e);
    let top = walk(&mut desk, id, &digest, &mut lines)?;
    let total = top.gross - top.from_above;
    desk.save();

    // The payer's one signature covers this one transfer. The token is one the factory fixed.
    let token = desk.token();
    if total > 0 {
        token.transfer(&payer, &desk.me, &total);
    }
    let mut amounts = Vec::from_array(e, [i128::from(app.number), total]);
    let mut waiting = Vec::new(e);
    for line in lines.iter() {
        let mut lot = desk.lot(line.lot)?;
        // A buyer takes what he bought and no more. A buyer who cannot receive stops the call: the
        // one above can leave this share out.
        let mut bought = 0;
        if let Some(app) = applications::read(e, line.lot) {
            if let Some(buyer) = app.sold_to {
                bought = app.bought.min(line.cash);
                if bought > 0 {
                    token.transfer(&desk.me, &buyer, &bought);
                }
            }
        }
        let rest = line.cash - bought;
        let sent = rest == 0 || matches!(token.try_transfer(&desk.me, &lot.payout, &rest), Ok(Ok(())));
        if !sent {
            settle::on_book(&mut lot, |b| b.park(rest))?;
            desk.state.owed += rest;
            desk.put_lot(&lot);
            waiting.push_back(line.lot);
        }
        let how = if sent { SENT } else { WAITS };
        let id = i128::from(line.lot);
        for number in [id, line.gross, line.holdback, line.from_above, line.cash, how, bought] {
            amounts.push_back(number);
        }
    }
    desk.note_list("chain_paid", id, &payer, amounts, &digest);
    desk.save();
    Ok(Paid { seq: desk.state.seq, total, waiting })
}

/// The payer of a lot pays now, less the fee the payee offered, and is paid when the invoice is.
pub fn pay_early(e: &Env, id: u32, digest: BytesN<32>, amount: i128) -> Result<i128, Error> {
    let mut desk = Desk::open(e);
    let lot = settle::lot(&mut desk, id)?;
    lot.payer.require_auth();
    settle::require_running(&lot, desk.now)?;
    let mut app = applications::waiting_on(&desk, &lot).ok_or(Error::NoApplication)?;
    if app.sold_to.is_some() {
        return Err(Error::Sold);
    }
    // The payer signs what he saw: the payee cannot put another application under his signature.
    if app.digest != digest {
        return Err(Error::ApplicationChanged);
    }
    if app.early_fee_bps == 0 || app.least == 0 {
        return Err(Error::WrongStatus);
    }
    let fee = books::part(app.least, app.early_fee_bps).map_err(settle::refused)?;
    let now = app.least - fee;
    if now != amount {
        return Err(Error::ApplicationChanged);
    }
    app.sold_to = Some(lot.payer.clone());
    app.bought = app.least;
    applications::write(e, id, &app);
    let amounts = [i128::from(app.number), app.least, now, fee];
    desk.note("paid_early", id, &lot.payer, &amounts, &app.digest);
    desk.save();
    desk.token().transfer(&lot.payer, &lot.payout, &now);
    Ok(now)
}
