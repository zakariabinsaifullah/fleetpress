//! How FleetPress talks to a site. The `SiteConnection` trait and its SSH and connector
//! implementations arrive in Phases 3 and 4 (see `docs/PLAN.md` §1.1).

use serde::{Deserialize, Serialize};

/// The two ways a site can be connected. The user chooses per site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "TEXT", rename_all = "lowercase")]
pub enum ConnectionMode {
    /// SSH + WP-CLI.
    Ssh,
    /// The FleetPress Connector plugin.
    Connector,
}

impl ConnectionMode {
    /// The name shown to users.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ssh => "SSH",
            Self::Connector => "plugin",
        }
    }
}
