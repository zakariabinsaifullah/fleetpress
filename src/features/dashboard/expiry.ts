import { canRun } from "@/features/runs/selection";
import type { Site } from "@/lib/api";

const DAY = 24 * 60 * 60 * 1000;
export const STALE_AFTER_DAYS = 7;
export const CERTIFICATE_WARNING_DAYS = 21;

/** Connected sites not checked for a week (or never). */
export function staleSites(sites: Site[], now: Date): Site[] {
  return sites.filter((site) => {
    if (!canRun(site)) {
      return false;
    }
    if (!site.lastCheckedAt) {
      return true;
    }
    return now.getTime() - new Date(site.lastCheckedAt).getTime() > STALE_AFTER_DAYS * DAY;
  });
}

export interface Expiring {
  site: Site;
  expiresAt: string;
  /** Whole days left; negative once expired. */
  daysLeft: number;
}

/** The stored health report's certificate expiry, if it has one. */
function certificateExpiry(site: Site): string | null {
  const health = site.lastHealth;
  if (typeof health !== "object" || health === null || !("certificateExpiresAt" in health)) {
    return null;
  }
  return typeof health.certificateExpiresAt === "string" ? health.certificateExpiresAt : null;
}

/** Sites whose certificate expires within three weeks, or already has. Soonest first. */
export function expiringCertificates(sites: Site[], now: Date): Expiring[] {
  return sites
    .flatMap((site) => {
      const expiresAt = certificateExpiry(site);
      if (!expiresAt) {
        return [];
      }
      const daysLeft = Math.floor((new Date(expiresAt).getTime() - now.getTime()) / DAY);
      return daysLeft <= CERTIFICATE_WARNING_DAYS ? [{ site, expiresAt, daysLeft }] : [];
    })
    .sort((a, b) => a.daysLeft - b.daysLeft);
}
