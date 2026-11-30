//! Connector plugin mode. Everything connector-specific lives under this module.

pub mod client;
pub mod connection;
pub mod errors;
pub mod pair;
pub mod signing;

#[cfg(test)]
pub(crate) mod live_tests;
