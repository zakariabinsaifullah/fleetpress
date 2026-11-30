type Json = string | { [key: string]: Json };

/** Flattens nested translations into dotted keys, e.g. `nav.dashboard`. */
export function flattenKeys(tree: Json, prefix = ""): string[] {
  if (typeof tree === "string") {
    return [prefix];
  }
  return Object.entries(tree).flatMap(([key, value]) => flattenKeys(value, prefix ? `${prefix}.${key}` : key));
}

/** Placeholders such as `{{version}}` used in a translated string. */
export function placeholders(text: string): string[] {
  return [...text.matchAll(/\{\{\s*(\w+)\s*\}\}/g)].map((match) => match[1] ?? "").sort();
}

/** Looks up a dotted key. Returns `undefined` when it is missing or not a string. */
export function lookup(tree: Json, key: string): string | undefined {
  let node: Json | undefined = tree;
  for (const part of key.split(".")) {
    if (node === undefined || typeof node === "string") {
      return undefined;
    }
    node = node[part];
  }
  return typeof node === "string" ? node : undefined;
}
