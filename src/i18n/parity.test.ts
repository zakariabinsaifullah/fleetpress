import { describe, expect, it } from "vitest";

import bn from "./bn.json";
import en from "./en.json";
import { flattenKeys, lookup, placeholders } from "./keys";

describe("translations", () => {
  const enKeys = flattenKeys(en).sort();
  const bnKeys = flattenKeys(bn).sort();

  it("Bangla has every English key", () => {
    expect(enKeys.filter((key) => !bnKeys.includes(key))).toEqual([]);
  });

  it("Bangla has no keys that English lacks", () => {
    expect(bnKeys.filter((key) => !enKeys.includes(key))).toEqual([]);
  });

  it("no translation is empty", () => {
    const empty = [
      ...enKeys.filter((key) => !lookup(en, key)?.trim()),
      ...bnKeys.filter((key) => !lookup(bn, key)?.trim()),
    ];
    expect(empty).toEqual([]);
  });

  it("placeholders match between languages", () => {
    const mismatched = enKeys.filter(
      (key) => placeholders(lookup(en, key) ?? "").join() !== placeholders(lookup(bn, key) ?? "").join(),
    );
    expect(mismatched).toEqual([]);
  });
});

describe("flattenKeys", () => {
  it("builds dotted keys", () => {
    expect(flattenKeys({ a: { b: "x", c: { d: "y" } }, e: "z" })).toEqual(["a.b", "a.c.d", "e"]);
  });
});
