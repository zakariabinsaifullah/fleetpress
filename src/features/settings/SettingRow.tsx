import type { ReactNode } from "react";

interface SettingRowProps {
  label: string;
  description: string;
  children: ReactNode;
}

/** One setting: its name and explanation on the left, its control on the right. */
export function SettingRow({ label, description, children }: SettingRowProps) {
  return (
    <section className="flex items-center justify-between gap-6 border-b py-5 last:border-b-0">
      <div>
        <h2 className="text-sm font-medium">{label}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{description}</p>
      </div>
      <div role="group" aria-label={label} className="flex shrink-0 items-center gap-2">
        {children}
      </div>
    </section>
  );
}
