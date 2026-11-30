import { describe, expect, it } from "vitest";

import bn from "@/i18n/bn.json";
import en from "@/i18n/en.json";

import { GUIDE_STEPS, HOSTS, parsePort, USUAL_PORT } from "./hosts";

describe("hosts", () => {
  it("has a name, where-to-find text, and a full guide for every host, in both languages", () => {
    for (const translations of [en, bn]) {
      for (const host of HOSTS) {
        expect(translations.connect.server.hosts[host]).toBeTruthy();
        expect(translations.connect.server.where[host]).toBeTruthy();
        for (const step of GUIDE_STEPS) {
          expect(translations.connect.key.guide[host][step]).toBeTruthy();
        }
      }
    }
  });

  it("knows a usual port for every host", () => {
    for (const host of HOSTS) {
      expect(USUAL_PORT[host]).toBeGreaterThan(0);
    }
    expect(USUAL_PORT.hostinger).toBe(65002);
    expect(USUAL_PORT.siteground).toBe(18765);
  });
});

describe("parsePort", () => {
  it("accepts 1 to 65535 and nothing else", () => {
    expect(parsePort("22")).toBe(22);
    expect(parsePort(" 65535 ")).toBe(65535);
    for (const bad of ["", "0", "65536", "22a", "-1", "2 2", "1.5"]) {
      expect(parsePort(bad)).toBeNull();
    }
  });
});
