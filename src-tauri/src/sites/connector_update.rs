//! Updating the FleetPress Connector plugin on a site to the version this app bundles,
//! over the connector's own signed connection.
//!
//! The site keeps its options (so the pairing survives), backs the old plugin up before
//! replacing it, and refreshes the rescue helper on its next request.

use std::path::Path;

use super::connect;
use crate::db::sites::Site;
use crate::db::{self};
use crate::error::{AppError, AppResult, code};
use crate::state::AppState;
use crate::transport::ConnectionMode;
use crate::transport::connector::pair::version_at_least;
use crate::transport::types::ConnectionReport;

/// The connector version inside this app (read from the plugin at build time).
pub const BUNDLED_VERSION: &str = env!("FLEETPRESS_BUNDLED_CONNECTOR_VERSION");

/// Whether this connector site runs an older connector than the app bundles.
pub fn is_outdated(site: &Site) -> bool {
    site.connection_mode == ConnectionMode::Connector
        && site
            .connector_version
            .as_deref()
            .is_some_and(|version| !version_at_least(version, BUNDLED_VERSION))
}

fn failed(message: &str, detail: Option<String>) -> AppError {
    AppError::Site {
        code: code::UPDATE_FAILED,
        message: message.to_owned(),
        hint: Some(
            "The old connector is still in place and the site is still connected. Try again, or update the plugin by hand in WordPress.",
        ),
        detail,
    }
}

/// Sends `zip` (the bundled connector) to the site and checks that the new version runs.
pub async fn update(state: &AppState, site_id: &str, zip: &Path) -> AppResult<ConnectionReport> {
    let site = db::sites::get(&state.db, site_id).await?;
    if site.connection_mode != ConnectionMode::Connector {
        return Err(AppError::NotSupported {
            mode: site.connection_mode,
            feature: "connector update".into(),
        });
    }
    let connection = connect::open(state, &site).await?;
    // Already active: the site keeps it active, so no activation request is needed.
    let result = connection.install_plugin_zip(zip, false).await?;
    if !result.success {
        return Err(failed(
            "The site could not install the new connector.",
            result.detail,
        ));
    }
    // A fresh request runs the new code: it reports its version and refreshes the
    // rescue helper as it loads.
    let report = connect::test(state, site_id).await?;
    let now = report.connector_version.as_deref().unwrap_or_default();
    if !version_at_least(now, BUNDLED_VERSION) {
        return Err(failed(
            "The site still runs the old connector after the update.",
            Some(format!(
                "expected {BUNDLED_VERSION}, the site reports {now}"
            )),
        ));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_version_is_read_from_the_plugin() {
        let plugin =
            include_str!("../../../connector-plugin/fleetpress-connector/fleetpress-connector.php");
        assert!(
            plugin.contains(&format!(
                "define( 'FLEETPRESS_CONNECTOR_VERSION', '{BUNDLED_VERSION}' );"
            )),
            "{BUNDLED_VERSION}"
        );
        assert!(version_at_least(BUNDLED_VERSION, "0.2.0"));
    }
}
