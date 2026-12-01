/**
 * Help topics for common problems. Every error code the backend can send belongs to
 * exactly one topic, so every error message can link to an explanation (tested).
 */
export const TOPICS = [
  {
    id: "sshLogin",
    codes: [
      "ssh_not_configured",
      "ssh_auth_failed",
      "ssh_password_rejected",
      "ssh_key_invalid",
      "ssh_key_passphrase",
      "ssh_key_not_found",
    ],
  },
  { id: "sshReach", codes: ["ssh_unreachable", "ssh_timeout", "ssh_disconnected"] },
  { id: "serverIdentity", codes: ["host_key_unknown", "host_key_changed", "host_already_trusted"] },
  {
    id: "serverTools",
    codes: [
      "php_missing",
      "wp_cli_missing",
      "wp_cli_download_failed",
      "wp_cli_checksum_mismatch",
      "wp_memory_exhausted",
      "remote_command_failed",
      "remote_timeout",
      "disk_full",
      "filesystem_credentials_required",
    ],
  },
  {
    id: "wordpress",
    codes: ["not_wordpress", "wp_database_error", "multisite_not_supported", "site_in_maintenance", "site_broken"],
  },
  {
    id: "pluginSetup",
    codes: [
      "connector_not_paired",
      "connector_not_installed",
      "connector_too_old",
      "connector_needs_https",
      "pairing_failed",
      "pairing_rate_limited",
    ],
  },
  {
    id: "pluginRequests",
    codes: [
      "connector_unauthorized",
      "connector_clock_wrong",
      "connector_blocked",
      "connector_busy",
      "connector_timeout",
      "connector_unreachable",
      "connector_redirected",
      "connector_error",
      "upload_too_large",
    ],
  },
  {
    id: "updatesBackups",
    codes: ["update_failed", "backup_failed", "restore_failed", "invalid_backup", "backup_not_found"],
  },
  { id: "runs", codes: ["run_already_active", "no_sites_selected", "run_not_found", "site_busy"] },
  {
    id: "input",
    codes: [
      "invalid_backup_retention",
      "duplicate_site_url",
      "invalid_site_name",
      "invalid_site_url",
      "invalid_tags",
      "invalid_notes",
      "invalid_slug",
      "invalid_extra_urls",
      "invalid_ssh_host",
      "invalid_ssh_port",
      "invalid_ssh_user",
      "invalid_wp_path",
      "invalid_connection_mode",
      "csv_invalid",
      "csv_missing_columns",
      "csv_too_large",
      "invalid_export_file",
      "invalid_report_month",
      "invalid_check_time",
      "changelog_unavailable",
      "app_update_failed",
      "run_in_progress",
      "site_not_found",
    ],
  },
  {
    id: "ai",
    codes: [
      "ai_path_refused",
      "ai_plan_invalid",
      "ai_not_approved",
      "ai_no_backup",
      "ai_validation_failed",
      "file_access_off",
      "ai_session_not_found",
      "ai_provider_failed",
      "ai_not_ready",
      "ai_session_active",
      "ai_question_empty",
      "invalid_ai_model",
      "invalid_api_key",
    ],
  },
  {
    id: "app",
    codes: ["database", "database_upgrade", "internal", "io", "keychain", "keychain_unavailable", "not_supported"],
  },
] as const satisfies readonly { id: string; codes: readonly string[] }[];

export type TopicId = (typeof TOPICS)[number]["id"];

/** The numbered steps each topic has under `help.topics.<id>.steps`. */
export const TOPIC_STEPS = ["1", "2", "3"] as const;

/** Words a beginner may not know, explained under `help.glossary.<id>`. */
export const GLOSSARY = [
  "ssh",
  "wpCli",
  "connector",
  "rescue",
  "fingerprint",
  "backup",
  "rollback",
  "healthCheck",
  "maintenance",
  "checkOnly",
] as const;

/** The help topic for an error code, if there is one. */
export function topicFor(code: string): TopicId | null {
  return TOPICS.find((topic) => (topic.codes as readonly string[]).includes(code))?.id ?? null;
}

/** Where an error's "How to fix this" link points. */
export function helpLink(code: string): string | null {
  const topic = topicFor(code);
  return topic ? `/help?topic=${topic}` : null;
}
