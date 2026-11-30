import { describe, expect, it } from "vitest";

import en from "@/i18n/en.json";

import { recommendMode, type HelperAnswers, type Recommendation } from "./recommend";

type Row = [HelperAnswers["hasSsh"], boolean, boolean, Recommendation["mode"], Recommendation["reason"]];

// Every combination of the three answers: 3 × 2 × 2 = 12.
const table: Row[] = [
  // hasSsh,  wantsRescue, canInstallPlugins → mode, reason
  ["yes", true, true, "ssh", "sshRescue"],
  ["yes", true, false, "ssh", "sshRescue"],
  ["yes", false, true, "ssh", "sshAvailable"],
  ["yes", false, false, "ssh", "sshAvailable"],
  ["no", true, true, "connector", "pluginRescueLimited"],
  ["no", true, false, null, "neither"],
  ["no", false, true, "connector", "pluginNoSsh"],
  ["no", false, false, null, "neither"],
  ["notSure", true, true, "connector", "pluginUnsureRescue"],
  ["notSure", true, false, "ssh", "sshOnlyOption"],
  ["notSure", false, true, "connector", "pluginUnsure"],
  ["notSure", false, false, "ssh", "sshOnlyOption"],
];

describe("recommendMode", () => {
  it.each(table)("ssh=%s rescue=%s plugins=%s → %s (%s)", (hasSsh, wantsRescue, canInstallPlugins, mode, reason) => {
    expect(recommendMode({ hasSsh, wantsRescue, canInstallPlugins })).toEqual({ mode, reason });
  });

  it("covers every combination exactly once", () => {
    const keys = new Set(table.map(([hasSsh, rescue, plugins]) => `${hasSsh}/${rescue}/${plugins}`));
    expect(keys.size).toBe(12);
  });

  it("never suggests the plugin when plugins cannot be installed, or SSH when there is none", () => {
    for (const [hasSsh, wantsRescue, canInstallPlugins] of table) {
      const { mode } = recommendMode({ hasSsh, wantsRescue, canInstallPlugins });
      if (!canInstallPlugins) expect(mode).not.toBe("connector");
      if (hasSsh === "no") expect(mode).not.toBe("ssh");
    }
  });

  it("has a one-line reason in the translations for every outcome", () => {
    for (const [, , , , reason] of table) {
      expect(en.wizard.helper.reason[reason]).toBeTruthy();
    }
  });
});
