//! SSH + WP-CLI mode. Everything SSH-specific lives under this module.

pub mod backup;
pub mod client;
pub mod command;
pub mod connect;
pub mod connection;
pub mod discover;
pub mod errors;
pub mod files;
pub mod inventory;
pub mod keys;
pub mod setup;
pub mod site;
pub mod wizard;
pub mod wpcli;

#[cfg(test)]
pub(crate) mod live_tests;
