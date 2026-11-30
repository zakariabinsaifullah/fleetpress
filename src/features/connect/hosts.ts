/** Hosting companies and panels the connect wizard has specific guidance for. */
export const HOSTS = ["cpanel", "hostinger", "siteground", "cloudways", "plesk", "other"] as const;
export type HostId = (typeof HOSTS)[number];

/** The SSH port each host usually uses. The user can always change it. */
export const USUAL_PORT: Record<HostId, number> = {
  cpanel: 22,
  hostinger: 65002,
  siteground: 18765,
  cloudways: 22,
  plesk: 22,
  other: 22,
};

/** The numbered steps in each host's "add the key" guide. */
export const GUIDE_STEPS = ["1", "2", "3"] as const;

/** A port number from what the user typed, or `null` if it is not one. */
export function parsePort(text: string): number | null {
  if (!/^\d{1,5}$/.test(text.trim())) {
    return null;
  }
  const port = Number(text);
  return port >= 1 && port <= 65535 ? port : null;
}
