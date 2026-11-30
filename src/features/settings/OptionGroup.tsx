import { Button } from "@/components/ui/button";

interface Option<T extends string> {
  value: T;
  label: string;
}

interface OptionGroupProps<T extends string> {
  label: string;
  description: string;
  options: readonly Option<T>[];
  value: T;
  onChange: (value: T) => void;
}

/** A labelled row of buttons where exactly one is selected. */
export function OptionGroup<T extends string>({ label, description, options, value, onChange }: OptionGroupProps<T>) {
  return (
    <section className="flex items-center justify-between gap-6 border-b py-5 last:border-b-0">
      <div>
        <h2 className="text-sm font-medium">{label}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{description}</p>
      </div>
      <div role="group" aria-label={label} className="flex shrink-0 gap-2">
        {options.map((option) => (
          <Button
            key={option.value}
            variant={option.value === value ? "default" : "outline"}
            aria-pressed={option.value === value}
            onClick={() => onChange(option.value)}
          >
            {option.label}
          </Button>
        ))}
      </div>
    </section>
  );
}
