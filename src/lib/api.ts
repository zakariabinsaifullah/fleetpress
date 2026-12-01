/**
 * The ONLY module that talks to the Rust backend.
 *
 * Every `invoke()` / `listen()` call lives here, with types that mirror the
 * Rust structs (which use `#[serde(rename_all = "camelCase")]`).
 */
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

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
  /** The first-run setup was finished or skipped. */
  onboardingDone: boolean;
  /** Back up plugins, themes and translations before updating them. WordPress core always is. */
  backupBeforeUpdates: boolean;
  /** The Claude model used with an API key (one of AI_MODELS). */
  aiModel: string;
  /** Whether an Anthropic API key is saved. The key itself never leaves the keychain. */
  hasAnthropicKey: boolean;
  /** Local "HH:MM" of the daily check, or null when it is off. */
  dailyCheckTime: string | null;
  /** This computer's offset from UTC, as last reported by the window. */
  utcOffsetMinutes: number;
  /** Look installed versions up in a public vulnerability database. Off by default. */
  securityAlerts: boolean;
}

/** Mirrors `settings::SettingsPatch`: fields left out stay as they are. */
export type SettingsPatch = Partial<Omit<Settings, "hasPagespeedKey" | "hasAnthropicKey">>;

/** Mirrors `ai::api::MODELS`. */
export const AI_MODELS = ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5", "claude-fable-5-2"] as const;

/** Mirrors `commands::ai::AiStatus`. */
export interface AiStatus {
  provider: AiProvider;
  cli: { path: string | null; version: string | null; signedIn: boolean | null };
  helperFound: boolean;
  hasApiKey: boolean;
  model: string;
}

export type AiSessionKind = "speed" | "seo" | "ask";
export type AiSessionStatus = "running" | "waiting_approval" | "applying" | "finished" | "failed" | "stopped";
export type AiRisk = "low" | "medium" | "high";

export interface AiPlanStep {
  id: string;
  title: string;
  tool: "edit_file" | "seo_meta_write" | "clear_caches";
  target: string;
  risk: AiRisk;
  why: string;
}

export interface AiPlan {
  summary: string;
  steps: AiPlanStep[];
}

export interface AiReport {
  summary: string;
  changes: string[];
  next_steps: string[];
}

/** Mirrors `db::ai::AiSession`. */
export interface AiSession {
  id: string;
  siteId: string;
  kind: AiSessionKind;
  provider: AiProvider;
  status: AiSessionStatus;
  plan: AiPlan | null;
  planApprovedAt: string | null;
  report: AiReport | null;
  error: string | null;
  createdAt: string;
  finishedAt: string | null;
}

/** Mirrors `db::ai::AiMessage`. */
export interface AiMessage {
  id: number;
  sessionId: string;
  ts: string;
  kind: "user" | "text" | "tool_call" | "tool_result" | "notice";
  content: { text?: string; name?: string; ok?: boolean; input?: unknown };
}

/** Mirrors `db::ai::AiChange`. */
export interface AiChange {
  id: string;
  sessionId: string;
  siteId: string;
  stepId: string;
  tool: string;
  target: string;
  backupId: string | null;
  summary: string;
  diff: string | null;
  status: "applied" | "undone" | "auto_restored";
  createdAt: string;
  undoneAt: string | null;
}

export interface AiSessionDetail {
  session: AiSession;
  messages: AiMessage[];
  changes: AiChange[];
}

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
  /** Updated first in runs that use "test sites first". */
  isTestSite: boolean;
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
  /** Accepts plugin and theme updates without a backup, when the user switched those off. */
  updateWithoutBackup: boolean;
}

/** Mirrors `transport::types::ConnectionReport`: the result of "Test connection". */
export interface ConnectionReport {
  wpVersion: string;
  phpVersion: string;
  siteUrl: string;
  multisite: boolean;
  freeDiskKb: number | null;
  capabilities: Capabilities;
  /** The Connector plugin's version; null in SSH mode. */
  connectorVersion: string | null;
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

/** Mirrors `db::runs::RunKind`. A check changes nothing on a site. */
export type RunKind = "check" | "update";

/** Mirrors `runner::RunOptions`: what the user chose for a run. */
export interface RunOptions {
  checkOnly: boolean;
  includeCore: boolean;
  includeThemes: boolean;
  includeTranslations: boolean;
  updateAnyway: boolean;
  /** Update test sites first; stop before the others if one has a problem. */
  testSitesFirst: boolean;
}

/** Mirrors `health::Level`. */
export type HealthLevel = "ok" | "warn" | "fail";

/** Mirrors `health::ReasonCode`. */
export type HealthReasonCode =
  | "notLoading"
  | "requestFailed"
  | "fatalError"
  | "databaseError"
  | "maintenance"
  | "titleMissing"
  | "sizeChanged"
  | "slower"
  | "redirectedElsewhere";

/** Mirrors `health::PageCheck`: what one page looked like. */
export interface PageCheck {
  url: string;
  status: number | null;
  responseMs: number;
  bytes: number;
  title: string | null;
  finalHost: string | null;
  markers: string[];
  failure: "timeout" | "unreachable" | "tls" | null;
  required: boolean;
}

/** Mirrors `health::HealthReport`: a site's health at one moment. */
export interface HealthReport {
  level: HealthLevel;
  reasons: { code: HealthReasonCode; url: string }[];
  pages: PageCheck[];
  checkedAt: string;
  /** When the site's TLS certificate expires (https sites, full checks). */
  certificateExpiresAt?: string | null;
}

/** Mirrors `runner::ChangeKind`. */
export type ChangeKind = "core" | "plugin" | "theme" | "translations";

/** Mirrors `runner::Outcome`. */
export type Outcome = "updated" | "rolledBack" | "failed" | "blocked" | "excluded" | "skipped";

/** Mirrors `runner::Change`: one thing a run did, or deliberately did not do, on a site. */
export interface Change {
  kind: ChangeKind;
  slug: string;
  name: string;
  from: string | null;
  to: string | null;
  outcome: Outcome;
  reason: string | null;
  /** Where the backup taken before the change is, if one was taken. */
  backup: string | null;
}

/** Mirrors `db::runs::Run`. */
export interface Run {
  id: string;
  kind: RunKind;
  status: RunStatus;
  options: Partial<RunOptions>;
  createdAt: string;
  startedAt: string | null;
  finishedAt: string | null;
  summary: Record<string, number> | null;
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
  /** A short code for why the site was skipped or failed. */
  error: string | null;
  beforeHealth: HealthReport | null;
  afterHealth: HealthReport | null;
  changes: Change[] | null;
}

/** Mirrors `db::runs::RunFilter`: fields left out match every run. */
export interface RunFilter {
  siteId?: string;
  status?: RunStatus;
}

/** Mirrors `db::runs::RunListItem`: a run in the history list. */
export interface RunListItem extends Run {
  siteNames: string[];
}

/** Mirrors `sites::backups::BackupList`. */
export interface BackupList {
  /** Newest first, without deleted ones. */
  backups: Backup[];
  /** Whether the site was asked which backups it has. If not, `problem` says why. */
  checked: boolean;
  problem: AppError | null;
}

/** Mirrors `commands::app::SavedFile`. */
export interface SavedFile {
  fileName: string;
  folder: string;
}

/** Mirrors `updates::UpdateCheck`. */
export type UpdateCheck =
  | { state: "notConfigured" }
  | { state: "upToDate" }
  | { state: "available"; version: string; notes: string | null; date: string | null };

/** Payload of the `update:progress` event. */
export interface UpdateProgress {
  downloaded: number;
  total: number | null;
}

/** Mirrors `security::Vulnerability`. */
export interface Vulnerability {
  siteId: string;
  siteName: string;
  kind: "plugin" | "theme";
  slug: string;
  name: string;
  version: string;
  title: string;
  fixedIn: string | null;
}

/** Mirrors `sites::offsite::OffsiteCopy`. */
export interface OffsiteCopy {
  fileName: string;
  size: number;
  /** Seconds since 1970. */
  savedAt: number;
}

/** Mirrors `changelog::Changelog`. */
export interface Changelog {
  available: boolean;
  entries: { version: string; lines: string[] }[];
  lastUpdated: string | null;
  url: string;
}

/** Mirrors `reports::ClientReport`. */
export interface ClientReport {
  tag: string | null;
  month: string;
  sites: {
    name: string;
    url: string;
    wordpress: string | null;
    checks: number;
    updates: { name: string; from: string | null; to: string | null; date: string }[];
    rolledBack: number;
    failed: number;
    lastHealth: HealthLevel | null;
  }[];
  totalUpdates: number;
  totalRolledBack: number;
}

/** Mirrors `sites::transfer::TransferReport`. */
export interface TransferReport {
  imported: number;
  alreadyThere: string[];
  failed: { name: string; code: string; message: string }[];
}

/** Mirrors `runner::service::RunDetail`. */
export interface RunDetail {
  run: Run;
  sites: RunSite[];
}

/** Mirrors `db::run_logs::RunLog`: one line of a run's log. */
export interface RunLog {
  id: number;
  runId: string;
  siteId: string | null;
  ts: string;
  level: "info" | "success" | "warning" | "error";
  step: string | null;
  /** English text, used when `key` has no translation. */
  message: string;
  /** Raw technical output for "Show technical details". Already redacted. */
  detail: string | null;
  /** Translated under `runLog.<key>` with `params`. */
  key: string | null;
  params: Record<string, string | number> | null;
}

/** Mirrors `db::backups::Backup`: a backup FleetPress recorded. */
export interface Backup {
  id: string;
  siteId: string;
  runId: string | null;
  kind: BackupRef["kind"];
  target: string;
  version: string | null;
  location: string;
  size: number | null;
  status: "available" | "restored" | "deleted" | "missing";
  createdAt: string;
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
  /** The site's backups, checked against what is really on the site. */
  listSiteBackups: (id: string): Promise<BackupList> => invoke("list_site_backups", { id }),
  deleteSiteBackup: (id: string, backupId: string): Promise<void> => invoke("delete_site_backup", { id, backupId }),
  cleanSiteBackups: (id: string): Promise<number> => invoke("clean_site_backups", { id }),

  /** Saves a diagnostics file (no passwords or keys) to the Downloads folder and shows it. */
  exportDiagnostics: (): Promise<SavedFile> => invoke("export_diagnostics"),
  // --- AI (Phase 8) ---
  aiStatus: (checkSignIn: boolean): Promise<AiStatus> => invoke("ai_status", { checkSignIn }),
  /** Saves the Anthropic API key in the keychain; `null` removes it. */
  setAiApiKey: (key: string | null): Promise<Settings> => invoke("set_ai_api_key", { key }),
  startAiSession: (siteId: string, kind: AiSessionKind, question: string | null): Promise<AiSession> =>
    invoke("start_ai_session", { siteId, kind, question }),
  /** The user's approval of the proposed plan. Nothing changes on the site before this. */
  approveAiPlan: (sessionId: string): Promise<AiSession> => invoke("approve_ai_plan", { sessionId }),
  declineAiPlan: (sessionId: string): Promise<AiSession> => invoke("decline_ai_plan", { sessionId }),
  askAi: (sessionId: string, question: string): Promise<AiSession> => invoke("ask_ai", { sessionId, question }),
  stopAiSession: (sessionId: string): Promise<boolean> => invoke("stop_ai_session", { sessionId }),
  getAiSession: (sessionId: string): Promise<AiSessionDetail> => invoke("get_ai_session", { sessionId }),
  listAiSessions: (siteId: string): Promise<AiSession[]> => invoke("list_ai_sessions", { siteId }),
  undoAiChange: (changeId: string): Promise<AiChange> => invoke("undo_ai_change", { changeId }),

  setSiteTest: (id: string, test: boolean): Promise<Site> => invoke("set_site_test", { id, test }),
  /** Known vulnerabilities across the sites (empty while security alerts are off). */
  securityAlerts: (): Promise<Vulnerability[]> => invoke("security_alerts"),
  /** Downloads a backup from the site to this computer; returns the kept copies. */
  downloadSiteBackup: (id: string, backupId: string): Promise<OffsiteCopy[]> =>
    invoke("download_site_backup", { id, backupId }),
  listOffsiteCopies: (id: string): Promise<OffsiteCopy[]> => invoke("list_offsite_copies", { id }),
  /** Sends a kept copy back to the site and restores it. */
  restoreOffsiteCopy: (id: string, fileName: string): Promise<HealthReport> =>
    invoke("restore_offsite_copy", { id, fileName }),
  /** What changed in a plugin between two versions, from WordPress.org (plain text). */
  updateChangelog: (slug: string, from: string, to: string): Promise<Changelog> =>
    invoke("update_changelog", { slug, from, to }),
  /** One month's report for a tag (or all sites), from stored runs only. */
  clientReport: (tag: string | null, month: string): Promise<ClientReport> => invoke("client_report", { tag, month }),
  saveReportFile: (fileName: string, html: string): Promise<SavedFile> =>
    invoke("save_report_file", { fileName, html }),
  /** Asks the releases page whether a newer FleetPress exists. */
  checkForUpdate: (): Promise<UpdateCheck> => invoke("check_for_update"),
  /** Downloads, checks, installs the new version and restarts. Refused during a run. */
  installUpdate: (): Promise<void> => invoke("install_update"),
  /** The Connector plugin version bundled with this app. */
  bundledConnectorVersion: (): Promise<string> => invoke("bundled_connector_version"),
  /** Updates a site's Connector plugin to the bundled version, over the connector itself. */
  updateSiteConnector: (id: string): Promise<ConnectionReport> => invoke("update_site_connector", { id }),
  /** Saves sites and settings, without any secrets, to a file in Downloads. */
  exportAppData: (): Promise<SavedFile> => invoke("export_app_data"),
  /** Adds the sites and settings from an export file; the sites start unconnected. */
  importAppData: (text: string): Promise<TransferReport> => invoke("import_app_data", { text }),

  // --- Checks and update runs ---
  /** Starts a run over the given sites. Rejects with `run_already_active` if one is in progress. */
  startRun: (siteIds: string[], options: RunOptions): Promise<Run> => invoke("start_run", { siteIds, options }),
  /** Asks the run to stop after its current step. */
  stopRun: (id: string): Promise<boolean> => invoke("stop_run", { id }),
  /** The id of the run in progress, if any. */
  activeRun: (): Promise<string | null> => invoke("active_run"),
  /** Stops the run after its current step, then closes the app. */
  stopRunAndQuit: (): Promise<void> => invoke("stop_run_and_quit"),
  listRuns: (filter: RunFilter = {}): Promise<RunListItem[]> => invoke("list_runs", { filter }),
  getRun: (id: string): Promise<RunDetail> => invoke("get_run", { id }),
  getRunLogs: (id: string): Promise<RunLog[]> => invoke("get_run_logs", { id }),
  listRunBackups: (id: string, siteId: string): Promise<Backup[]> => invoke("list_run_backups", { id, siteId }),
  /** Puts a backup back in place, then checks the site. */
  restoreSiteBackup: (id: string, backupId: string): Promise<HealthReport> =>
    invoke("restore_site_backup", { id, backupId }),
  /** Switches a plugin off on a site that is not loading, then checks the site. */
  disableSitePlugin: (id: string, slug: string): Promise<HealthReport> => invoke("disable_site_plugin", { id, slug }),
};

/** Stops listening. */
export type Unlisten = () => void;

function on<T>(event: string, handler: (payload: T) => void): Promise<Unlisten> {
  return listen<T>(event, ({ payload }) => handler(payload));
}

/** Live progress from the backend. Everything sent here is already saved, so nothing is lost if nobody listens. */
export const events = {
  onRunLog: (handler: (log: RunLog) => void) => on("run:log", handler),
  onRunSiteStatus: (handler: (site: RunSite) => void) => on("run:site-status", handler),
  onRunFinished: (handler: (run: Run) => void) => on("run:finished", handler),
  /** The user tried to close the window while a run was in progress. */
  onCloseRequested: (handler: () => void) => on<null>("app:close-requested", handler),
  onAiMessage: (handler: (message: AiMessage) => void) => on("ai:message", handler),
  onAiSession: (handler: (session: AiSession) => void) => on("ai:session", handler),
  /** Download progress while a new FleetPress version is being installed. */
  onUpdateProgress: (handler: (progress: UpdateProgress) => void) => on("update:progress", handler),
};
