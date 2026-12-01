import { describe, expect, it } from "vitest";

import { versionAtLeast } from "./connectorVersion";

describe("versionAtLeast", () => {
  it("compares number by number", () => {
    expect(versionAtLeast("0.10.0", "0.9.5")).toBe(true);
    expect(versionAtLeast("0.1.0", "0.2.0")).toBe(false);
    expect(versionAtLeast("0.2.0", "0.2.0")).toBe(true);
    expect(versionAtLeast("1.0", "1.0.0")).toBe(true);
  });
});
