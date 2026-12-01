import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

/** A technical value (address, version, fingerprint, number) in the monospace font. */
export function Mono({ children, className }: { children: ReactNode; className?: string }) {
  return <span className={cn("font-mono text-[0.92em] tracking-tight", className)}>{children}</span>;
}
