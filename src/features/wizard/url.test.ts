import { describe, expect, it } from "vitest";

import { needsHttpsForPlugin } from "./url";

describe("needsHttpsForPlugin", () => {
  it("is true only for plain http to a remote server", () => {
    expect(needsHttpsForPlugin("http://example.com")).toBe(true);
    expect(needsHttpsForPlugin("https://example.com")).toBe(false);
    expect(needsHttpsForPlugin("http://localhost:8082")).toBe(false);
    expect(needsHttpsForPlugin("http://127.0.0.1:8082")).toBe(false);
    expect(needsHttpsForPlugin("http://dev.localhost")).toBe(false);
    expect(needsHttpsForPlugin("not a url")).toBe(false);
  });
});
