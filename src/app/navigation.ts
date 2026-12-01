import {
  CircleHelp,
  FileText,
  Globe,
  LayoutDashboard,
  ListChecks,
  Puzzle,
  Settings,
  type LucideIcon,
} from "lucide-react";

export interface NavItem {
  path: string;
  /** i18n key under `nav.` */
  labelKey: "dashboard" | "sites" | "plugins" | "runs" | "reports" | "settings" | "help";
  icon: LucideIcon;
}

/** The menu, in small groups: the work, then the app itself. */
export const NAV_GROUPS: readonly (readonly NavItem[])[] = [
  [
    { path: "/", labelKey: "dashboard", icon: LayoutDashboard },
    { path: "/sites", labelKey: "sites", icon: Globe },
    { path: "/plugins", labelKey: "plugins", icon: Puzzle },
    { path: "/runs", labelKey: "runs", icon: ListChecks },
    { path: "/reports", labelKey: "reports", icon: FileText },
  ],
  [
    { path: "/settings", labelKey: "settings", icon: Settings },
    { path: "/help", labelKey: "help", icon: CircleHelp },
  ],
];

export const NAV_ITEMS: readonly NavItem[] = NAV_GROUPS.flat();
