import { CircleHelp, Globe, LayoutDashboard, ListChecks, Settings, type LucideIcon } from "lucide-react";

export interface NavItem {
  path: string;
  /** i18n key under `nav.` */
  labelKey: "dashboard" | "sites" | "runs" | "settings" | "help";
  icon: LucideIcon;
}

export const NAV_ITEMS: readonly NavItem[] = [
  { path: "/", labelKey: "dashboard", icon: LayoutDashboard },
  { path: "/sites", labelKey: "sites", icon: Globe },
  { path: "/runs", labelKey: "runs", icon: ListChecks },
  { path: "/settings", labelKey: "settings", icon: Settings },
  { path: "/help", labelKey: "help", icon: CircleHelp },
];
