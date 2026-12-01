import { describe, expect, it } from "vitest";

import type { RunListItem, Site } from "@/lib/api";

import { offerSetup, setupStage, setupUnfinished } from "./setup";

const site = (id: string, connectionStatus: Site["connectionStatus"]) => ({ id, name: id, connectionStatus }) as Site;
const run = (id: string, status: RunListItem["status"]) => ({ id, status }) as RunListItem;

describe("first-run setup", () => {
  it("is offered only on a fresh install", () => {
    expect(offerSetup({ onboardingDone: false }, [])).toBe(true);
    expect(offerSetup({ onboardingDone: true }, []), "skipped or finished").toBe(false);
    expect(offerSetup({ onboardingDone: false }, [site("a", "connected")]), "already has sites").toBe(false);
  });

  it("reminds the user to finish only once setup has started", () => {
    expect(setupUnfinished({ onboardingDone: false }, [site("a", "pending")])).toBe(true);
    expect(setupUnfinished({ onboardingDone: false }, [])).toBe(false);
    expect(setupUnfinished({ onboardingDone: true }, [site("a", "pending")])).toBe(false);
  });

  it("picks up where the user left off", () => {
    expect(setupStage([], [])).toEqual({ stage: "addSite" });
    const pending = site("a", "pending");
    expect(setupStage([pending], [])).toEqual({ stage: "connect", site: pending });
    expect(setupStage([pending, site("b", "error")], [])).toEqual({ stage: "check" });
    expect(setupStage([site("a", "connected")], [run("r1", "running")])).toEqual({ stage: "checking", runId: "r1" });
    expect(setupStage([site("a", "connected")], [run("r2", "running"), run("r1", "failed")])).toEqual({
      stage: "done",
      runId: "r1",
    });
  });
});
