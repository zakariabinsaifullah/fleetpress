/**
 * Every word a user reads must come from the translation files (src/i18n), so the app
 * works in every language it ships in. This rule reports words written straight into
 * JSX: text between tags, and the attributes a user can read or hear.
 *
 * Text with no letters ("·", "→", "{count} / {total}") is allowed. So are brand names
 * and technical tokens that are never translated, listed in ALLOWED.
 */

/** Attributes whose value is shown to the user or read out by a screen reader. */
const READABLE_ATTRIBUTES = new Set([
  "title",
  "alt",
  "placeholder",
  "aria-label",
  "aria-description",
  "aria-placeholder",
  "label",
]);

/** Words that are the same in every language. */
const ALLOWED = new Set(["FleetPress", "WordPress", "SSH", "WP-CLI", "PHP"]);

const hasWords = (text) => /\p{L}/u.test(text) && !ALLOWED.has(text.trim());

/** @type {import("eslint").Rule.RuleModule} */
export const noLiteralUiText = {
  meta: {
    type: "problem",
    docs: { description: "Show user-facing text through i18n keys, not literal strings in JSX." },
    messages: {
      text: "“{{text}}” is shown to the user. Put it in src/i18n/en.json and bn.json and use t().",
    },
    schema: [],
  },
  create(context) {
    const report = (node, text) =>
      context.report({ node, messageId: "text", data: { text: text.trim().slice(0, 40) } });
    return {
      JSXText(node) {
        if (hasWords(node.value)) {
          report(node, node.value);
        }
      },
      JSXAttribute(node) {
        const name = typeof node.name.name === "string" ? node.name.name : "";
        if (!READABLE_ATTRIBUTES.has(name) || !node.value) {
          return;
        }
        const value = node.value;
        if (value.type === "Literal" && typeof value.value === "string" && hasWords(value.value)) {
          report(value, value.value);
        }
        if (
          value.type === "JSXExpressionContainer" &&
          value.expression.type === "Literal" &&
          typeof value.expression.value === "string" &&
          hasWords(value.expression.value)
        ) {
          report(value, value.expression.value);
        }
      },
      // {"Some words"} between tags.
      JSXExpressionContainer(node) {
        const parent = node.parent;
        const expression = node.expression;
        if (
          parent?.type === "JSXElement" &&
          expression.type === "Literal" &&
          typeof expression.value === "string" &&
          hasWords(expression.value)
        ) {
          report(expression, expression.value);
        }
      },
    };
  },
};

export default { rules: { "no-literal-ui-text": noLiteralUiText } };
