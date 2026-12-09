// @ts-check
import js from "@eslint/js";
import { defineConfig } from "eslint/config";
import reactHooks from "eslint-plugin-react-hooks";
import globals from "globals";
import tseslint from "typescript-eslint";

export default defineConfig([
  { ignores: ["dist/**", "src-tauri/**", ".yarn/**"] },
  {
    files: ["**/*.{ts,tsx}"],
    extends: [
      js.configs.recommended,
      tseslint.configs.recommended,
      reactHooks.configs.flat.recommended,
    ],
    languageOptions: { globals: globals.browser },
  },
  {
    // Interface text lives in src/i18n (M15), so every language gets it.
    // Text that is the same in every language (a product name, a symbol, an
    // example in the language practiced) goes in as a `{"…"}` expression.
    files: ["src/**/*.tsx"],
    ignores: ["src/i18n/**", "src/showcase/**"],
    rules: {
      "no-restricted-syntax": [
        "error",
        {
          selector: "JSXText[value=/[A-Za-z]{2,}/]",
          message: "Put interface text in src/i18n and read it with useMessages().",
        },
        {
          selector:
            "JSXAttribute[name.name=/^(aria-label|title|placeholder|alt)$/] > Literal[value=/[A-Za-z]{2,}/]",
          message: "Put interface text in src/i18n and read it with useMessages().",
        },
      ],
    },
  },
]);
