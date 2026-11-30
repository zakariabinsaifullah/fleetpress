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
  capabilities: Capabilities | null;
  inventory: Inventory | null;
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

/** Mirrors `transport::types::Capabilities`: what a connection can do. */
export interface Capabilities {
  dbBackup: boolean;
  rescue: boolean;
  coreRollback: boolean;
  fileAccess: boolean;
  loopback: boolean;
  selfUpdate: boolean;
}

/** Mirrors `transport::types::ConnectionReport`: the result of "Test connection". */
export interface ConnectionReport {
  wpVersion: string;
  phpVersion: string;
  siteUrl: string;
  multisite: boolean;
  freeDiskKb: number | null;
  capabilities: Capabilities;
}

/** Mirrors `transport::types::BlockedReason`: why an update exists but cannot be installed. */
export type BlockedReason = "requirements" | "licence";

/** Mirrors `transport::types::ExtensionInfo`: a plugin or a theme. */
export interface ExtensionInfo {
  slug: string;
  name: string;
  version: string;
  updateVersion: string | null;
  active: boolean;
  autoUpdate: boolean;
  updateBlockedReason: BlockedReason | null;
}

/** Mirrors `transport::types::CoreInfo`. */
export interface CoreInfo {
  version: string;
  updateVersion: string | null;
  updateKind: "minor" | "major" | null;
  minorUpdateVersion: string | null;
}

/** Mirrors `transport::types::Inventory`. */
export interface Inventory {
  core: CoreInfo;
  plugins: ExtensionInfo[];
  themes: ExtensionInfo[];
  translationUpdates: number;
  /** Read with plugins switched off because one was breaking WordPress. */
  partial: boolean;
}

/** Mirrors `transport::types::BackupRef`: a backup that exists on the site. */
export interface BackupRef {
  kind: "plugin" | "theme" | "languages" | "db" | "file";
  target: string;
  version: string | null;
  location: string;
  size: number | null;
}

/** Mirrors `db::ssh_keys::SshKey`. Only the public half ever reaches the frontend. */
export interface SshKey {
  id: string;
  label: string;
  publicKey: string;
  fingerprint: string;
  createdAt: string;
}

/** Mirrors `transport::ssh::wizard::ServerDetails`. */
export interface ServerDetails {
  host: string;
  port: number;
  user: string;
  keyId?: string | null;
}

/** Mirrors `transport::ssh::wizard::HostKeyScan`: who a server says it is. */
export interface HostKeyScan {
  status: "new" | "trusted" | "changed";
  keyType: string;
  fingerprint: string;
  trustedFingerprint: string | null;
}

/** Mirrors `transport::ssh::wpcli::ServerInfo`: what was found on the server. */
export interface ServerInfo {
  phpVersion: string | null;
  systemWpCli: string | null;
  installedWpCli: string | null;
  isRoot: boolean;
}

/** Mirrors `transport::ssh::discover::WpCandidate`: a WordPress folder on the server. */
export interface WpCandidate {
  path: string;
  siteUrl: string | null;
  matches: boolean;
}

/** Mirrors `commands::connector::SavedPlugin`. */
export interface SavedPlugin {
  fileName: string;
  folder: string;
}

/** Mirrors `commands::connector::AdminPage`: the wp-admin pages the wizard can open. */
export type AdminPage = "uploadPlugin" | "fleetpressTools";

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

  // --- Connecting over SSH (the steps of the connect wizard) ---
  sshPublicKey: (id: string): Promise<SshKey> => invoke("ssh_public_key", { id }),
  sshImportKey: (label: string, keyText: string, passphrase: string | null): Promise<SshKey> =>
    invoke("ssh_import_key", { label, keyText, passphrase }),
  sshSaveServer: (id: string, server: ServerDetails): Promise<Site> => invoke("ssh_save_server", { id, server }),
  sshScanHost: (id: string): Promise<HostKeyScan> => invoke("ssh_scan_host", { id }),
  /** `replaceChanged` must only be true after the user explicitly confirmed a changed server identity. */
  sshTrustHost: (id: string, fingerprint: string, replaceChanged: boolean): Promise<HostKeyScan> =>
    invoke("ssh_trust_host", { id, fingerprint, replaceChanged }),
  /** The password is used once by the backend and is never stored. */
  sshInstallKey: (id: string, password: string): Promise<void> => invoke("ssh_install_key", { id, password }),
  sshCheckServer: (id: string): Promise<ServerInfo> => invoke("ssh_check_server", { id }),
  sshInstallWpCli: (id: string): Promise<ServerInfo> => invoke("ssh_install_wp_cli", { id }),
  sshFindWordpress: (id: string): Promise<WpCandidate[]> => invoke("ssh_find_wordpress", { id }),
  sshChooseWordpress: (id: string, path: string): Promise<Site> => invoke("ssh_choose_wordpress", { id, path }),
  sshRemoveFromServer: (id: string): Promise<Site> => invoke("ssh_remove_from_server", { id }),

  // --- Connecting with the Connector plugin ---
  /** Saves the bundled plugin zip to the Downloads folder and shows it in the file manager. */
  saveConnectorPlugin: (): Promise<SavedPlugin> => invoke("save_connector_plugin"),
  /** Opens one of the site's wp-admin pages in the browser. The address is built by the backend. */
  openSiteAdmin: (id: string, page: AdminPage): Promise<void> => invoke("open_site_admin", { id, page }),
  connectorPair: (id: string, code: string): Promise<Site> => invoke("connector_pair", { id, code }),
  connectorUnpair: (id: string): Promise<Site> => invoke("connector_unpair", { id }),

  // --- Using a connection (both modes) ---
  testSiteConnection: (id: string): Promise<ConnectionReport> => invoke("test_site_connection", { id }),
  refreshSiteInventory: (id: string): Promise<Site> => invoke("refresh_site_inventory", { id }),
  listSiteBackups: (id: string): Promise<BackupRef[]> => invoke("list_site_backups", { id }),
  deleteSiteBackup: (id: string, backup: BackupRef): Promise<void> => invoke("delete_site_backup", { id, backup }),
  cleanSiteBackups: (id: string): Promise<number> => invoke("clean_site_backups", { id }),
};
