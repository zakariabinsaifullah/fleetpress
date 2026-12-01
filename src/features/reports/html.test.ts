import { describe, expect, it } from "vitest";

import type { ClientReport } from "@/lib/api";

import { escapeHtml, reportHtml } from "./html";

const t = (key: string, values?: Record<string, unknown>) => `${key}${values ? JSON.stringify(values) : ""}`;

describe("client report file", () => {
  it("escapes everything that came from sites", () => {
    expect(escapeHtml(`<script>"x" & 'y'</script>`)).toBe(
      "&lt;script&gt;&quot;x&quot; &amp; &#39;y&#39;&lt;/script&gt;",
    );
    const report: ClientReport = {
      tag: "acme",
      month: "2026-11",
      totalUpdates: 1,
      totalRolledBack: 0,
      sites: [
        {
          name: "<img src=x onerror=alert(1)>",
          url: "https://shop.example",
          wordpress: "6.8",
          checks: 2,
          updates: [{ name: "Akismet", from: "5.5", to: "5.6", date: "2026-11-03" }],
          rolledBack: 0,
          failed: 0,
          lastHealth: "ok",
        },
      ],
    };
    const html = reportHtml(report, t, "en", "November 2026");
    expect(html).not.toContain("<img");
    expect(html).toContain("&lt;img src=x");
    expect(html).toContain("Akismet");
    expect(html).not.toContain("<script");
  });
});
