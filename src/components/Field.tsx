import { useId, type ComponentProps } from "react";
import { useTranslation } from "react-i18next";

import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";

interface FieldProps extends ComponentProps<typeof Input> {
  label: string;
  /** A short explanation shown under the input. */
  hint?: string;
  /** Marks the field as one the user may leave empty. */
  optional?: boolean;
}

/** A labelled text input with an optional hint. */
export function Field({ label, hint, optional = false, ...input }: FieldProps) {
  const { t } = useTranslation();
  const id = useId();
  const hintId = `${id}-hint`;

  return (
    <div className="flex flex-col gap-1.5">
      <Label htmlFor={id}>
        {label}
        {optional ? <span className="font-normal text-muted-foreground">({t("common.optional")})</span> : null}
      </Label>
      <Input id={id} aria-describedby={hint ? hintId : undefined} autoComplete="off" spellCheck={false} {...input} />
      {hint ? (
        <p id={hintId} className="text-xs text-muted-foreground">
          {hint}
        </p>
      ) : null}
    </div>
  );
}
