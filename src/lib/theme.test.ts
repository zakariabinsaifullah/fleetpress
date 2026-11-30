import { describe, expect, it } from "vitest";

import { isTheme, resolvesToDark } from "./theme";

describe("resolvesToDark", () => {
  it("follows an explicit choice whatever the computer prefers", () => {
    expect(resolvesToDark("dark", false)).toBe(true);
    expect(resolvesToDark("light", true)).toBe(false);
  });

  it("follows the computer when set to system", () => {
    expect(resolvesToDark("system", true)).toBe(true);
    expect(resolvesToDark("system", false)).toBe(false);
  });
});

describe("isTheme", () => {
  it("rejects unknown values", () => {
    expect(isTheme("dark")).toBe(true);
    expect(isTheme("blue")).toBe(false);
    expect(isTheme(null)).toBe(false);
  });
});
