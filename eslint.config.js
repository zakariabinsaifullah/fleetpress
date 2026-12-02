import js from "@eslint/js";
import prettier from "eslint-config-prettier";
import reactHooks from "eslint-plugin-react-hooks";
import globals from "globals";
import tseslint from "typescript-eslint";

import fleetpress from "./eslint-rules/no-literal-ui-text.js";

export default tseslint.config(
  { ignores: ["dist", "target", "src-tauri/gen", "src-tauri/target", "src/components/ui", "website"] },
  js.configs.recommended,
  ...tseslint.configs.strict,
  {
    files: ["src/**/*.{ts,tsx}"],
    languageOptions: { globals: globals.browser },
    plugins: { "react-hooks": reactHooks, fleetpress },
    rules: {
      ...reactHooks.configs.recommended.rules,
      // Every word a user reads comes from src/i18n (English and Bangla).
      "fleetpress/no-literal-ui-text": "error",
      "@typescript-eslint/no-explicit-any": "error",
      // Architecture rule: only src/lib/api.ts may talk to the Rust backend.
      "no-restricted-imports": [
        "error",
        {
          patterns: [
            {
              group: ["@tauri-apps/*"],
              message: "Call the backend through src/lib/api.ts only.",
            },
          ],
        },
      ],
    },
  },
  {
    files: ["src/lib/api.ts"],
    rules: { "no-restricted-imports": "off" },
  },
  {
    // Tests write example UI text on purpose.
    files: ["src/**/*.test.{ts,tsx}"],
    rules: { "fleetpress/no-literal-ui-text": "off" },
  },
  {
    files: ["*.config.{js,ts}", "scripts/*.mjs", "eslint-rules/*.js"],
    languageOptions: { globals: globals.node },
  },
  prettier,
);
