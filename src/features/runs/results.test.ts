import i18next from "i18next";
import { describe, expect, it } from "vitest";

import bn from "@/i18n/bn.json";
import en from "@/i18n/en.json";
import type { Change, HealthReport, RunDetail, RunLog, RunSite } from "@/lib/api";

import {
  buildReport,
  changeText,
  culprit,
  groupChanges,
  leftBroken,
  progress,
  siteNote,
  waitingUpdates,
  type Translate,
} from "./results";

const instance = i18next.createInstance();
await instance.init({
  resources: { en: { translation: en }, bn: { translation: bn } },
  lng: "en",
  fallbackLng: "en",
  interpolation: { escapeValue: false },
});

function translator(language: "en" | "bn"): Translate {
  const t = instance.getFixedT(language);
  return (key, values) => t(key, values ?? {});
}

function health(level: HealthReport["level"], reasons: HealthReport["reasons"] = []): HealthReport {
  return { level, reasons, pages: [], checkedAt: "2026-11-30T08:00:00Z" };
}

function change(overrides: Partial<Change>): Change {
  return {
    kind: "plugin",
    slug: "x",
    name: "X",
    from: "1.0",
    to: "2.0",
    outcome: "updated",
    reason: null,
    backup: null,
    ...overrides,
  };
}

function runSite(overrides: Partial<RunSite>): RunSite {
  return {
    runId: "run",
    siteId: "site",
    siteName: "Site",
    position: 0,
    status: "succeeded",
    currentStep: "done",
    startedAt: null,
    finishedAt: null,
    error: null,
    beforeHealth: health("ok"),
    afterHealth: health("ok"),
    changes: [],
    ...overrides,
  };
}

function log(siteId: string, key: string, params: RunLog["params"] = null): RunLog {
  return { id: 0, runId: "run", siteId, ts: "", level: "info", step: null, message: "", detail: null, key, params };
}

/** An update run with one of everything. */
const UPDATE_RUN: RunDetail = {
  run: {
    id: "run",
    kind: "update",
    status: "partial",
    options: {},
    createdAt: "",
    startedAt: "",
    finishedAt: "",
    summary: null,
  },
  sites: [
    runSite({
      siteId: "shop",
      siteName: "Flower Shop",
      status: "partial",
      afterHealth: health("warn", [{ code: "slower", url: "https://shop.example/" }]),
      changes: [
        change({ kind: "core", slug: "", name: "WordPress", from: "6.8.1", to: "6.8.3" }),
        change({ slug: "akismet", name: "Akismet", from: "5.5", to: "5.6" }),
        change({ slug: "fp-breaker", name: "FP Breaker", outcome: "rolledBack", reason: "broke_site" }),
        change({ slug: "forms", name: "Forms", outcome: "failed", reason: "update_failed" }),
        change({ slug: "pro", name: "Pro Slider", to: "9.0", outcome: "blocked", reason: "licence" }),
        change({ slug: "cf7", name: "Contact Form 7", to: "6.2", outcome: "blocked", reason: "requirements" }),
        change({ slug: "pinned", name: "Pinned", outcome: "excluded" }),
        change({ kind: "translations", slug: "", name: "", from: null, to: null }),
      ],
    }),
    runSite({
      siteId: "blog",
      siteName: "Blog",
      status: "skipped",
      error: "unhealthy_before",
      beforeHealth: health("fail", [{ code: "notLoading", url: "https://blog.example/" }]),
      afterHealth: null,
      changes: [],
    }),
    runSite({
      siteId: "old",
      siteName: "Old Site",
      status: "failed",
      error: "ssh_unreachable",
      beforeHealth: null,
      afterHealth: null,
      changes: null,
    }),
  ],
};

const CHECK_RUN: RunDetail = {
  run: { ...UPDATE_RUN.run, kind: "check", status: "succeeded" },
  sites: [
    runSite({ siteId: "shop", siteName: "Flower Shop", afterHealth: null }),
    runSite({ siteId: "blog", siteName: "Blog", afterHealth: null }),
  ],
};
const CHECK_LOGS = [log("shop", "inventoryFound", { count: 3 }), log("blog", "inventoryNone")];

describe("the report", () => {
  it("summarizes an update run in English", () => {
    expect(buildReport({ detail: UPDATE_RUN, logs: [], t: translator("en"), when: "30 Nov 2026, 14:05" }))
      .toMatchInlineSnapshot(`
      "FleetPress update report
      Date: 30 Nov 2026, 14:05

      Flower Shop: Done, with problems
      Updated:
      - WordPress: 6.8.1 → 6.8.3
      - Akismet: 5.5 → 5.6
      - Translations: updated
      Rolled back:
      - FP Breaker: 2.0 broke the site, so 1.0 was put back
      Did not work:
      - Forms: the update did not go through
      Needs your attention:
      - Pro Slider 9.0: needs a licence before it can be installed
      - Contact Form 7 6.2: needs a newer WordPress or PHP than this site has
      Left alone, as you asked:
      - Pinned: on this site's “never update” list
      Site health: Healthy before, Needs a look after
      - https://shop.example/ became much slower

      Blog: Skipped
      The site was already showing a problem before the run, so nothing was changed.
      Site health: Not loading
      - https://blog.example/ answers with an error

      Old Site: Failed
      FleetPress could not reach the server.
      "
    `);
  });

  it("summarizes an update run in Bangla", () => {
    expect(buildReport({ detail: UPDATE_RUN, logs: [], t: translator("bn"), when: "৩০ নভে, ২০২৬" }))
      .toMatchInlineSnapshot(`
      "FleetPress আপডেট রিপোর্ট
      তারিখ: ৩০ নভে, ২০২৬

      Flower Shop: সম্পন্ন, তবে সমস্যা ছিল
      আপডেট হয়েছে:
      - ওয়ার্ডপ্রেস: 6.8.1 → 6.8.3
      - Akismet: 5.5 → 5.6
      - অনুবাদ: আপডেট হয়েছে
      আগের ভার্সনে ফেরানো হয়েছে:
      - FP Breaker: 2.0 সাইট ভেঙে দিয়েছিল, তাই 1.0 ফিরিয়ে আনা হয়েছে
      কাজ হয়নি:
      - Forms: আপডেট সম্পন্ন হয়নি
      আপনার নজর দরকার:
      - Pro Slider 9.0: ইনস্টল করার আগে লাইসেন্স দরকার
      - Contact Form 7 6.2: এই সাইটের চেয়ে নতুন ওয়ার্ডপ্রেস বা PHP দরকার
      আপনার কথামতো হাত দেওয়া হয়নি:
      - Pinned: এই সাইটের “কখনো আপডেট নয়” তালিকায় আছে
      সাইটের অবস্থা: আগে সুস্থ, পরে একবার দেখা দরকার
      - https://shop.example/ অনেক ধীর হয়ে গেছে

      Blog: বাদ দেওয়া হয়েছে
      রানের আগে থেকেই সাইটে সমস্যা দেখা যাচ্ছিল, তাই কিছুই বদলানো হয়নি।
      সাইটের অবস্থা: লোড হচ্ছে না
      - https://blog.example/ ত্রুটি দেখাচ্ছে

      Old Site: ব্যর্থ
      FleetPress সার্ভারে পৌঁছাতে পারেনি।
      "
    `);
  });

  it("summarizes a check in both languages", () => {
    expect(buildReport({ detail: CHECK_RUN, logs: CHECK_LOGS, t: translator("en"), when: "30 Nov 2026" }))
      .toMatchInlineSnapshot(`
      "FleetPress check report
      Date: 30 Nov 2026

      Flower Shop: Done
      3 updates are waiting.
      Site health: Healthy

      Blog: Done
      Everything is up to date.
      Site health: Healthy
      "
    `);
    expect(buildReport({ detail: CHECK_RUN, logs: CHECK_LOGS, t: translator("bn"), when: "৩০ নভে, ২০২৬" }))
      .toMatchInlineSnapshot(`
      "FleetPress চেক রিপোর্ট
      তারিখ: ৩০ নভে, ২০২৬

      Flower Shop: সম্পন্ন
      3টি আপডেট অপেক্ষায় আছে।
      সাইটের অবস্থা: সুস্থ

      Blog: সম্পন্ন
      সবকিছু হালনাগাদ আছে।
      সাইটের অবস্থা: সুস্থ
      "
    `);
  });

  it("never leaves a placeholder or a missing translation in the text", () => {
    for (const language of ["en", "bn"] as const) {
      for (const [detail, logs] of [
        [UPDATE_RUN, []],
        [CHECK_RUN, CHECK_LOGS],
      ] as const) {
        const text = buildReport({ detail, logs: [...logs], t: translator(language), when: "now" });
        expect(text).not.toMatch(/\{\{|runs\.|errors\.|sites\./);
      }
    }
  });
});

describe("results", () => {
  const t = translator("en");

  it("groups changes by what happened", () => {
    const groups = groupChanges(UPDATE_RUN.sites[0]?.changes ?? null);
    expect(Object.fromEntries(Object.entries(groups).map(([name, list]) => [name, list.length]))).toEqual({
      updated: 3,
      rolledBack: 1,
      failed: 1,
      attention: 2,
      leftAlone: 1,
    });
    expect(groupChanges(null).updated).toEqual([]);
  });

  it("describes every kind of change", () => {
    expect(changeText(change({ outcome: "rolledBack", reason: "broke_site_disabled" }), t)).toBe(
      "X: 2.0 broke the site and could not be put back, so the plugin was switched off",
    );
    expect(changeText(change({ outcome: "failed", reason: "backup_failed" }), t)).toBe(
      "X: not updated, because its backup failed",
    );
    expect(changeText(change({ outcome: "failed", reason: "rollback_failed" }), t)).toBe(
      "X 2.0: the update broke the site and could not be undone",
    );
    expect(changeText(change({ kind: "core", outcome: "failed", reason: "broke_site", to: "7.0" }), t)).toBe(
      "WordPress 7.0: the site stopped loading after this update",
    );
    expect(changeText(change({ kind: "core", outcome: "skipped", reason: "no_db_backup", to: "7.0" }), t)).toBe(
      "WordPress 7.0: not updated, because this site cannot back up its database",
    );
    // A reason this version does not know still gives a sentence.
    expect(changeText(change({ outcome: "failed", reason: "something_new" }), t)).toBe(
      "X: the update did not go through",
    );
  });

  it("explains why a site was skipped or failed", () => {
    expect(siteNote({ status: "skipped", error: "locked" }, t)).toBe(
      "Another run was working on this site, so it was skipped.",
    );
    expect(siteNote({ status: "failed", error: "ssh_unreachable" }, t)).toBe(en.errors.ssh_unreachable.message);
    expect(siteNote({ status: "failed", error: "no_such_code" }, t)).toBe("FleetPress could not finish this site.");
    expect(siteNote({ status: "interrupted", error: null }, t)).toBe(
      "FleetPress closed while working on this site. Check it now.",
    );
    expect(siteNote({ status: "stopped", error: null }, t)).toBe(
      "Stopped, as you asked. What was left was not started.",
    );
    expect(siteNote({ status: "succeeded", error: null }, t)).toBeNull();
  });

  it("reads how many updates were waiting from the run's own log", () => {
    expect([...waitingUpdates(CHECK_LOGS)]).toEqual([
      ["shop", 3],
      ["blog", 0],
    ]);
  });

  it("knows when a run left a site broken", () => {
    expect(leftBroken({ afterHealth: health("fail"), error: null })).toBe(true);
    expect(leftBroken({ afterHealth: null, error: "core_broke_site" })).toBe(true);
    expect(leftBroken({ afterHealth: health("warn"), error: null })).toBe(false);
    expect(leftBroken({ afterHealth: null, error: "unhealthy_before" })).toBe(false);
  });

  it("names the change that most likely broke the site", () => {
    const updated = change({ slug: "a", backup: "a.tgz" });
    const undone = change({ slug: "b", outcome: "failed", reason: "rollback_failed", backup: "b.tgz" });
    const notTried = change({ slug: "c", outcome: "failed", reason: "backup_failed" });
    expect(culprit([updated, undone, change({ slug: "d", outcome: "blocked" })])?.slug).toBe("b");
    expect(culprit([updated, notTried])?.slug).toBe("c");
    expect(culprit([undone, notTried])?.slug).toBe("b");
    expect(culprit([updated, change({ slug: "e", backup: "e.tgz" })])?.slug).toBe("e");
    expect(culprit(null)).toBeNull();
  });

  it("measures progress through the steps", () => {
    expect(progress({ status: "queued", currentStep: null })).toBe(0);
    expect(progress({ status: "running", currentStep: "connect" })).toBeCloseTo(1 / 11);
    expect(progress({ status: "running", currentStep: "plugins" })).toBeCloseTo(6 / 11);
    expect(progress({ status: "running", currentStep: "unknown" })).toBe(0);
    expect(progress({ status: "skipped", currentStep: "connect" })).toBe(1);
  });
});
