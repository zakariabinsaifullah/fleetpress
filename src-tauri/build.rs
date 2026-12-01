//! Build script: Tauri's own setup, plus the version of the connector plugin this app
//! bundles, so the app can offer it to sites that run an older one.

use std::fs;

const PLUGIN_MAIN: &str = "../connector-plugin/fleetpress-connector/fleetpress-connector.php";

fn main() {
    println!("cargo:rerun-if-changed={PLUGIN_MAIN}");
    let source = fs::read_to_string(PLUGIN_MAIN).unwrap_or_default();
    let version = source
        .lines()
        .find_map(|line| {
            let rest = line
                .trim()
                .strip_prefix("define( 'FLEETPRESS_CONNECTOR_VERSION', '")?;
            rest.split('\'').next()
        })
        .unwrap_or("0.0.0");
    println!("cargo:rustc-env=FLEETPRESS_BUNDLED_CONNECTOR_VERSION={version}");
    tauri_build::build()
}
