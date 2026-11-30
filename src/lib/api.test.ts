import { describe, expect, it } from "vitest";

import { isAppError, toAppError } from "./api";

describe("isAppError", () => {
  it("accepts what the backend sends", () => {
    expect(isAppError({ code: "database", message: "FleetPress could not read or save its data." })).toBe(true);
    expect(isAppError({ code: "io", message: "x", hint: "y", detail: "z" })).toBe(true);
  });

  it("rejects anything else", () => {
    for (const value of [null, undefined, "boom", 42, {}, { code: 1, message: "x" }, { code: "x" }, new Error("x")]) {
      expect(isAppError(value)).toBe(false);
    }
  });
});

describe("toAppError", () => {
  it("passes backend errors through unchanged", () => {
    const error = { code: "duplicate_site_url", message: "A site with this address is already in FleetPress." };
    expect(toAppError(error)).toBe(error);
  });

  it("wraps unexpected failures as an internal error and keeps the cause as detail", () => {
    expect(toAppError(new Error("ipc closed"))).toEqual({
      code: "internal",
      message: "Something unexpected went wrong inside FleetPress.",
      detail: "Error: ipc closed",
    });
  });
});
