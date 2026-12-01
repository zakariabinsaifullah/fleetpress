import { Linter } from "eslint";
import { describe, expect, it } from "vitest";
import tseslint from "typescript-eslint";

import fleetpress from "../../eslint-rules/no-literal-ui-text.js";

const linter = new Linter({ configType: "flat" });

function problems(code: string): string[] {
  return linter
    .verify(
      code,
      [
        {
          files: ["**/*.tsx"],
          languageOptions: { parser: tseslint.parser, parserOptions: { ecmaFeatures: { jsx: true } } },
          plugins: { fleetpress },
          rules: { "fleetpress/no-literal-ui-text": "error" },
        },
      ],
      "Example.tsx",
    )
    .map((message) => message.message);
}

describe("the hard-coded UI text lint rule", () => {
  it("fails on words written into JSX", () => {
    expect(problems(`export const A = () => <p>Save changes</p>;`)).toHaveLength(1);
    expect(problems(`export const A = () => <button title="Delete site" />;`)).toHaveLength(1);
    expect(problems(`export const A = () => <input placeholder={"Search"} aria-label="Search sites" />;`)).toHaveLength(
      2,
    );
    expect(problems(`export const A = () => <p>{"Loading…"}</p>;`)).toHaveLength(1);
    expect(problems(`export const A = () => <p>সংরক্ষণ</p>;`), "any language").toHaveLength(1);
  });

  it("allows translated text, symbols, and names that are never translated", () => {
    const ok = [
      `export const A = ({ t }) => <p title={t("x")}>{t("save")}</p>;`,
      `export const A = ({ n }) => <p>{n} · → —</p>;`,
      `export const A = () => <p>FleetPress</p>;`,
      `export const A = () => <div className="flex gap-2" data-state="open" />;`,
    ];
    for (const code of ok) {
      expect(problems(code), code).toEqual([]);
    }
  });
});
