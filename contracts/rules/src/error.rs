use soroban_sdk::contracterror;

/// The numbers are part of the interface: the app shows its own sentence for each. Never renumber.
#[contracterror]
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    // what was sent
    BadTerms = 1,
    BadLotTerms = 2,
    BadAmount = 3,
    AmountTooSmall = 4,
    SameParty = 5,
    // what is not there
    NoSuchLot = 10,
    NoSuchCase = 11,
    NoSuchChange = 12,
    // who is asking
    NotAParty = 20,
    // not in this state, not at this time
    WrongStatus = 30,
    TooEarly = 31,
    TooLate = 32,
    NothingDue = 33,
    // money
    WrongInvoiceNumber = 40,
    MoreThanHeld = 41,
    CertifierNotShared = 42,
    // bounds
    TooManyLots = 50,
    TooDeep = 51,
    CaseAlreadyOpen = 52,
    // the optional vault
    VaultOff = 60,
    VaultUnavailable = 61,
    // applications for payment
    NoApplication = 70,
    /// A figure is not the one that was signed or looked at.
    ApplicationChanged = 71,
    SharesExceed = 72,
    /// Somebody would get less than the smallest sum he signed for.
    LessThanSigned = 73,
    /// A company below is waiting and is neither included nor left out.
    NotAccounted = 74,
    /// The application is inside the one above, which is still waiting.
    Included = 75,
    TooManyShares = 76,
    /// Somebody paid it early.
    Sold = 77,
}
