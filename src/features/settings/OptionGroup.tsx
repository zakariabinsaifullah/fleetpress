import { Button } from "@/components/ui/button";

import { SettingRow } from "./SettingRow";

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

/** A setting with a few choices, shown as a row of buttons where exactly one is selected. */
export function OptionGroup<T extends string>({ label, description, options, value, onChange }: OptionGroupProps<T>) {
  return (
    <SettingRow label={label} description={description}>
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
    </SettingRow>
  );
}
