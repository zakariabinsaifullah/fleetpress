/** Numbers in sentences ("3 updates") use the language's own digits: ৩ in Bangla. */
export function localDigits(value: unknown, _format: string | undefined, language: string | undefined): unknown {
  return typeof value === "number" && language
    ? new Intl.NumberFormat(language, { useGrouping: false }).format(value)
    : value;
}
