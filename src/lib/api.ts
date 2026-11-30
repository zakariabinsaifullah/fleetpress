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

/** Mirrors `transport::ConnectionMode`. `connector` is the FleetPress Connector plugin. */
export const CONNECTION_MODES = ["ssh", "connector"] as const;
export type ConnectionMode = (typeof CONNECTION_MODES)[number];

/** Mirrors `db::sites::ConnectionStatus`. */
export type ConnectionStatus = "pending" | "connected" | "error";

/** Mirrors `db::runs::RunStatus`. */
export type RunStatus =
  "queued" | "running" | "succeeded" | "partial" | "failed" | "skipped" | "stopped" | "interrupted";

/** Mirrors `db::sites::Site`. JSON columns whose shape arrives in later phases are `unknown`. */
export interface Site {
  id: string;
  name: string;
  url: string;
  connectionMode: ConnectionMode;
  connectionStatus: ConnectionStatus;
  sshHost: string | null;
  sshPort: number;
  sshUser: string | null;
  sshKeyId: string | null;
  wpPath: string | null;
  wpCliCmd: string | null;
  connectorKeyId: string | null;
  connectorSiteId: string | null;
  connectorVersion: string | null;
  connectorRouteStyle: "pretty" | "query" | null;
  tags: string[];
  notes: string;
  extraCheckUrls: string[];
  excludedSlugs: string[];
  capabilities: unknown;
  inventory: unknown;
  inventoryCheckedAt: string | null;
  updatesCount: number;
  lastHealth: unknown;
  lastCheckedAt: string | null;
  wpVersion: string | null;
  phpVersion: string | null;
  needsAttention: string | null;
  lockedByRunId: string | null;
  lockedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/** Mirrors `sites::CreateSite`. */
export interface CreateSite {
  name: string;
  url: string;
  connectionMode: ConnectionMode;
  tags?: string[];
  notes?: string;
  sshHost?: string | null;
  sshPort?: number | null;
  sshUser?: string | null;
  wpPath?: string | null;
}

/** Mirrors `sites::UpdateSite`. */
export interface UpdateSite {
  name: string;
  url: string;
  tags: string[];
  notes: string;
  extraCheckUrls: string[];
  excludedSlugs: string[];
}

/** Mirrors `sites::probe::ProbeReport`: what answered at an address. */
export interface ProbeReport {
  reachable: boolean;
  status: number | null;
  finalUrl: string | null;
  looksLikeWordpress: boolean;
  title: string | null;
  problem: "timeout" | "unreachable" | "tls" | "httpError" | null;
}

/** Mirrors `sites::UrlCheck`. */
export interface UrlCheck {
  normalizedUrl: string;
  duplicate: boolean;
  probe: ProbeReport;
}

/** Mirrors `sites::import::ImportReport`. */
export interface ImportReport {
  imported: number;
  errors: { line: number; code: string; message: string }[];
}

/** Mirrors `db::runs::RunSite`: one site's part in one run. */
export interface RunSite {
  runId: string;
  siteId: string;
  siteName: string;
  position: number;
  status: RunStatus;
  currentStep: string | null;
  startedAt: string | null;
  finishedAt: string | null;
  error: string | null;
  beforeHealth: unknown;
  afterHealth: unknown;
  changes: unknown;
}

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

  listSites: (): Promise<Site[]> => invoke("list_sites"),
  getSite: (id: string): Promise<Site> => invoke("get_site", { id }),
  /** Normalizes an address, looks for a duplicate and checks what answers there. */
  checkSiteUrl: (url: string, exceptSiteId?: string): Promise<UrlCheck> =>
    invoke("check_site_url", { url, exceptSiteId: exceptSiteId ?? null }),
  createSite: (input: CreateSite): Promise<Site> => invoke("create_site", { input }),
  updateSite: (id: string, input: UpdateSite): Promise<Site> => invoke("update_site", { id, input }),
  switchSiteConnection: (id: string, mode: ConnectionMode): Promise<Site> =>
    invoke("switch_site_connection", { id, mode }),
  deleteSite: (id: string): Promise<void> => invoke("delete_site", { id }),
  importSites: (csv: string): Promise<ImportReport> => invoke("import_sites", { csv }),
  siteHistory: (id: string): Promise<RunSite[]> => invoke("site_history", { id }),
};
