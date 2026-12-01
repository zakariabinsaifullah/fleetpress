//! AI with Claude (Phase 8): sessions that look at a site, propose a plan, and, only after
//! the user approves it, make backed-up, checked changes that can be undone.

pub mod api;
pub mod backups;
pub mod changes;
pub mod cli;
pub mod gates;
#[cfg(test)]
mod live_tests;
pub mod local_api;
pub mod paths;
pub mod prompts;
pub mod session;
pub mod stream;
pub mod tools;
