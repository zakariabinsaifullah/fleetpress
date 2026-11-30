/**
 * The ONLY module that talks to the Rust backend.
 *
 * Every `invoke()` / `listen()` call lives here, with types that mirror the
 * Rust structs (which use `#[serde(rename_all = "camelCase")]`).
 */
import { getVersion } from "@tauri-apps/api/app";

export const api = {
  /** The app version from `tauri.conf.json`. */
  appVersion: (): Promise<string> => getVersion(),
};
