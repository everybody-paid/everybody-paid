//! Upper bounds. They keep every call inside the network limits and make `last_day` finite.

pub const BPS: i128 = 10_000;
/// The version of the code, answered by the factory and every site: contracts/VERSIONS.md.
pub const VERSION: u32 = 3;
/// Companies that one chain payment can pay: the network's limit on events in a transaction.
pub const MAX_SHARES: u32 = 32;
/// Lots below one lot that can have an application waiting at the same time.
pub const MAX_ASKING: u32 = 40;
/// 10 percent, the highest rate in the rules we read (VOB/B section 17(6), KRS 371.410).
pub const MAX_RATE_BPS: u32 = 1_000;
/// Client, main contractor and two tiers of subcontractors below: lots at depth 0 to 3.
pub const MAX_DEPTH: u32 = 4;
/// One open claim for each payer above the lot (at most 4) and one open question about completion.
pub const MAX_OPEN_CASES: u32 = 5;
pub const MAX_ADJUDICATORS: u32 = 3;
pub const MAX_LOTS: u32 = 1_000;
/// The last places of a site, which only the client can fill: offers from below stop before them.
pub const CLIENT_PLACES: u32 = 100;
pub const MAX_PAGE: u32 = 20;
pub const MAX_TITLE_BYTES: u32 = 64;
/// 100 billion units of a token with 7 decimals. Leaves room for `amount * BPS` in i128.
pub const MAX_GROSS: i128 = 1_000_000_000_000_000_000;

pub const DAY: u64 = 86_400;
/// For the periods to certify, to answer, to decide and to object.
pub const MAX_PERIOD: u64 = 90 * DAY;
/// How long an application for payment can wait.
pub const MAX_APPLICATION: u64 = 90 * DAY;
pub const MAX_DEFECTS: u64 = 5 * 365 * DAY;
pub const MAX_LONG_STOP_AHEAD: u64 = 10 * 365 * DAY;

/// Ledgers of about 5 seconds. Every write lifts the entry back to 120 days when under 60 days are left.
/// The network allows 180 days at most, a holdback runs for years: see docs/DESIGN.md, "Time to live".
pub const TTL_THRESHOLD: u32 = 1_036_800;
pub const TTL_EXTEND_TO: u32 = 2_073_600;
