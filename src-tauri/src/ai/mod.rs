//! AI with Claude (Phase 8): sessions that look at a site, propose a plan, and, only after
//! the user approves it, make backed-up, checked changes that can be undone.

pub mod gates;
pub mod paths;
pub mod stream;
