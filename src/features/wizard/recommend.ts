import type { ConnectionMode } from "@/lib/api";

/** Answers to the three "Help me choose" questions. */
export interface HelperAnswers {
  /** Does your hosting give you SSH access? */
  hasSsh: "yes" | "no" | "notSure";
  /** Do you want FleetPress to be able to fix a site that's completely down? */
  wantsRescue: boolean;
  /** Are you allowed to install plugins on this site? */
  canInstallPlugins: boolean;
}

/** i18n key under `wizard.helper.reason`. */
export type RecommendationReason =
  | "sshRescue"
  | "sshAvailable"
  | "sshOnlyOption"
  | "pluginNoSsh"
  | "pluginRescueLimited"
  | "pluginUnsure"
  | "pluginUnsureRescue"
  | "neither";

export interface Recommendation {
  /** `null` when neither way can work yet. */
  mode: ConnectionMode | null;
  reason: RecommendationReason;
}

/**
 * Suggests a connection method. It is only a suggestion: the user always makes the final choice.
 *
 * - SSH available → SSH (the more powerful way, and the only one that always rescues).
 * - No SSH → the plugin, if plugins may be installed; otherwise nothing works yet.
 * - Not sure about SSH → the plugin (works anywhere), unless plugins may not be installed.
 */
export function recommendMode({ hasSsh, wantsRescue, canInstallPlugins }: HelperAnswers): Recommendation {
  if (hasSsh === "yes") {
    return { mode: "ssh", reason: wantsRescue ? "sshRescue" : "sshAvailable" };
  }
  if (!canInstallPlugins) {
    return hasSsh === "no" ? { mode: null, reason: "neither" } : { mode: "ssh", reason: "sshOnlyOption" };
  }
  if (hasSsh === "no") {
    return { mode: "connector", reason: wantsRescue ? "pluginRescueLimited" : "pluginNoSsh" };
  }
  return { mode: "connector", reason: wantsRescue ? "pluginUnsureRescue" : "pluginUnsure" };
}
