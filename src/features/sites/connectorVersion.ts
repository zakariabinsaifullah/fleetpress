/** Compares dotted versions number by number, like the backend: 0.10.0 is newer than 0.9.5. */
export function versionAtLeast(found: string, needed: string): boolean {
  const numbers = (version: string) => version.split(/[.+-]/).map((part) => Number.parseInt(part, 10) || 0);
  const [a, b] = [numbers(found), numbers(needed)];
  for (let index = 0; index < Math.max(a.length, b.length); index += 1) {
    const [x, y] = [a[index] ?? 0, b[index] ?? 0];
    if (x !== y) {
      return x > y;
    }
  }
  return true;
}
