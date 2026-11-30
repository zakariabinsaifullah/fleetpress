/**
 * The ONLY module that talks to the Rust backend.
 *
 * Every `invoke()` / `listen()` call lives here, with types that mirror the
 * Rust structs (which use `#[serde(rename_all = "camelCase")]`).
 */
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";

import type { Language } from "@/i18n";
import type { Theme } from "@/lib/theme";

/** Mirrors `settings::CorePolicy`: which WordPress core updates a run may install. */
export const CORE_POLICIES = ["none", "minor", "major"] as const;
export type CorePolicy = (typeof CORE_POLICIES)[number];

/** Mirrors `settings::AiProvider`. */
export type AiProvider = "claudeCli" | "anthropicApi";

/** Mirrors `settings::{MIN,MAX}_BACKUP_RETENTION`. */
export const BACKUP_RETENTION_MIN = 1;
export const BACKUP_RETENTION_MAX = 20;

/** Mirrors `settings::Settings`. */
export interface Settings {
  language: Language;
  theme: Theme;
  coreUpdatePolicy: CorePolicy;
  backupRetention: number;
  aiProvider: AiProvider;
  hasPagespeedKey: boolean;
}

/** Mirrors `settings::SettingsPatch`: fields left out stay as they are. */
export type SettingsPatch = Partial<Omit<Settings, "hasPagespeedKey">>;

/** Mirrors `error::ErrorPayload`: what every failed command rejects with. */
export interface AppError {
  /** Stable identifier; translated under `errors.<code>` in the i18n files. */
  code: string;
  /** Plain-language English fallback. */
  message: string;
  /** A beginner-friendly next step. */
  hint?: string;
  /** Raw technical output for "Show technical details". Already redacted. */
  detail?: string;
}

export function isAppError(value: unknown): value is AppError {
  if (typeof value !== "object" || value === null) {
    return false;
  }
  const candidate = value as Record<string, unknown>;
  return typeof candidate.code === "string" && typeof candidate.message === "string";
}

/** Turns whatever a failed call threw into an `AppError`. */
export function toAppError(value: unknown): AppError {
  if (isAppError(value)) {
    return value;
  }
  return { code: "internal", message: "Something unexpected went wrong inside FleetPress.", detail: String(value) };
}

export const api = {
  /** The app version from `tauri.conf.json`. */
  appVersion: (): Promise<string> => getVersion(),

  getSettings: (): Promise<Settings> => invoke("get_settings"),
  updateSettings: (patch: SettingsPatch): Promise<Settings> => invoke("update_settings", { patch }),
};
