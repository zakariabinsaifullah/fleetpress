/** A date and time in the user's language, e.g. "30 Nov 2026, 14:05". */
export function formatDateTime(iso: string, language: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" }).format(date);
}

/** A site address without the scheme, for display: "https://example.com" → "example.com". */
export function displayUrl(url: string): string {
  return url.replace(/^https?:\/\//, "");
}
