import { cn } from "cn";

/**
 * The look of a native `<select>`, matching `Input` and `Button` heights. Native selects
 * keep the system menu, which is the most accessible choice for short lists.
 */
export function selectClassName(size: "default" | "sm" = "default", className?: string): string {
  return cn(
    "rounded-lg border border-input bg-transparent text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 dark:bg-input/30",
    size === "default" ? "h-9 px-3" : "h-8 px-2.5 text-[0.8rem]",
    className,
  );
}
