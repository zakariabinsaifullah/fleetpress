import { Minus, Plus } from "lucide-react";

import { Button } from "@/components/ui/button";

import { SettingRow } from "./SettingRow";

interface NumberStepperProps {
  label: string;
  description: string;
  decreaseLabel: string;
  increaseLabel: string;
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
}

/** A whole-number setting changed one step at a time, kept between `min` and `max`. */
export function NumberStepper(props: NumberStepperProps) {
  const { label, description, decreaseLabel, increaseLabel, value, min, max, onChange } = props;

  return (
    <SettingRow label={label} description={description}>
      <Button
        variant="outline"
        size="icon"
        aria-label={decreaseLabel}
        disabled={value <= min}
        onClick={() => onChange(value - 1)}
      >
        <Minus aria-hidden="true" />
      </Button>
      <output aria-live="polite" className="w-8 text-center text-sm font-medium tabular-nums">
        {value}
      </output>
      <Button
        variant="outline"
        size="icon"
        aria-label={increaseLabel}
        disabled={value >= max}
        onClick={() => onChange(value + 1)}
      >
        <Plus aria-hidden="true" />
      </Button>
    </SettingRow>
  );
}
