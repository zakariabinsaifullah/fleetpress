//! Tauri commands. Each one is thin: take input, call a service, return its result.
//! No SQL, SSH or HTTP here.

pub mod ai;
pub mod app;
pub mod connection;
pub mod connector;
pub mod runs;
pub mod settings;
pub mod sites;
