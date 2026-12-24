//! The Everybody Paid service: sign-in, companies, projects and files; it pays network fees within limits, keeps
//! the record of every site, writes the documents and reminds before dates. It holds no right in any site:
//! everything it does there could be done by anybody else, and everything it shows of the chain can be
//! recomputed from the chain (`holdback verify`).

pub mod accounts;
pub mod api;
pub mod application;
pub mod backup;
pub mod calendar;
pub mod chain;
pub mod check;
pub mod config;
pub mod crank;
pub mod db;
pub mod demo;
pub mod events;
pub mod follow;
pub mod forecast;
pub mod funds;
pub mod inbox;
pub mod jobs;
pub mod live;
pub mod log;
pub mod mail;
pub mod news;
pub mod notify;
pub mod papers;
pub mod passkey;
pub mod payment;
pub mod pdf;
pub mod preview;
pub mod push;
pub mod record;
pub mod rights;
pub mod rpc;
pub mod sample;
pub mod scval;
pub mod keyring;
pub mod sponsor;
pub mod store;
pub mod text;
pub mod totals;
pub mod tx;
pub mod verify;
pub mod views;
