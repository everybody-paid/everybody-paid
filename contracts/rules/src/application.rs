//! Applications for payment and the chain payment: what each company asks for, and what one press does.

use soroban_sdk::{contracttype, Address, BytesN, Vec};

/// What a payee signs.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationRequest {
    /// Everything asked for, the shares of the companies below included.
    pub gross: i128,
    /// The smallest sum the applicant accepts to receive now. A payment that would give him less fails.
    pub least: i128,
    /// The highest fee for being paid early that he accepts, in basis points. 0: no early payment.
    pub early_fee_bps: u32,
    /// At most 90 days ahead, and never later than that of any share.
    pub valid_until: u64,
    /// The lots directly below that are included, each with the digest its owner signed.
    pub shares: Vec<(u32, BytesN<32>)>,
    /// Lots directly below that applied and are not included. Every waiting one is in one list.
    pub left_out: Vec<u32>,
    /// SHA-256 of the paper: trades, progress, photos, reasons for leaving out.
    pub doc: BytesN<32>,
}

/// An application as stored, at most one for each lot.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Application {
    /// The invoice number it will consume.
    pub number: u32,
    pub gross: i128,
    pub least: i128,
    pub early_fee_bps: u32,
    pub valid_until: u64,
    pub shares: Vec<(u32, BytesN<32>)>,
    pub left_out: Vec<u32>,
    /// Companies in this subtree, this one included.
    pub count: u32,
    pub doc: BytesN<32>,
    /// SHA-256 over the site, the lot and every field above: covers the whole subtree.
    pub digest: BytesN<32>,
    /// False once withdrawn or sent back.
    pub open: bool,
    /// Who paid it early. Whoever pays this invoice number sends him what he bought.
    pub sold_to: Option<Address>,
    /// How much of this invoice he bought: the `least` of the application he paid early. 0: not sold.
    /// Whatever a payment gives beyond it stays with the payee.
    pub bought: i128,
}

/// What one company gets and keeps in a chain payment.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Share {
    pub lot: u32,
    pub gross: i128,
    /// Set aside in the holdback account under this lot.
    pub holdback: i128,
    /// The part of the holdback that was already there under the lot above.
    pub from_above: i128,
    /// Sent to the company.
    pub cash: i128,
}

/// What `pay_application` did.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Paid {
    pub seq: u32,
    /// What left the payer's wallet, in one transfer.
    pub total: i128,
    /// Lots whose money could not be sent and waits for them.
    pub waiting: Vec<u32>,
}
