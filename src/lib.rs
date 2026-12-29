//! short: a fast, self-hostable URL shortener.
//!
//! The layers, each using only the ones below it: [`app`] (wiring) and
//! [`http`] (redirects, pages, sessions), [`service`] (the API contract),
//! [`usecase`] (the rules), [`domain`] (types), with [`data`] (SQLite,
//! TalusDB, outside services) implementing the ports `usecase` declares.

pub mod app;
pub mod clicks_worker;
pub mod config;
pub mod data;
pub mod domain;
pub mod http;
pub mod limits;
pub mod metrics;
pub mod service;
pub mod telemetry;
pub mod updater;
pub mod usecase;
pub mod webhooks;

/// The version: that of the Git tag it was released from, or `dev`.
pub const VERSION: &str = match option_env!("SHORT_VERSION") {
    Some(version) => version,
    None => "dev",
};
