import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { PageHeader } from "@/components/PageHeader";
import { StepDetails } from "@/features/wizard/StepDetails";
import { StepFinish } from "@/features/wizard/StepFinish";
import { StepMethod } from "@/features/wizard/StepMethod";
import type { ConnectionMode } from "@/lib/api";
import { cn } from "@/lib/utils";

const STEPS = ["details", "method", "finish"] as const;

/** The "Add site" wizard: site → connection method → finish. */
export function AddSitePage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const [step, setStep] = useState(0);
  const [details, setDetails] = useState({ name: "", url: "" });
  /** The address as the backend normalized it, once it has been checked. */
  const [checkedUrl, setCheckedUrl] = useState("");
  const [mode, setMode] = useState<ConnectionMode | null>(null);

  return (
    <div className="mx-auto max-w-3xl">
      <PageHeader title={t("wizard.title")} />

      <ol
        className="mb-8 flex items-center gap-3 text-sm"
        aria-label={t("wizard.stepOf", { current: step + 1, total: STEPS.length })}
      >
        {STEPS.map((name, index) => (
          <li key={name} className="flex items-center gap-3" aria-current={index === step ? "step" : undefined}>
            <span
              className={cn(
                "flex size-6 items-center justify-center rounded-full border text-xs font-medium tabular-nums",
                index <= step ? "border-primary bg-primary text-primary-foreground" : "text-muted-foreground",
              )}
            >
              {index + 1}
            </span>
            <span className={index === step ? "font-medium" : "text-muted-foreground"}>
              {t(`wizard.steps.${name}`)}
            </span>
            {index < STEPS.length - 1 ? <span className="h-px w-8 bg-border" aria-hidden="true" /> : null}
          </li>
        ))}
      </ol>

      {step === 0 ? (
        <StepDetails
          name={details.name}
          url={details.url}
          onChange={setDetails}
          onNext={(check) => {
            setCheckedUrl(check.normalizedUrl);
            setStep(1);
          }}
        />
      ) : null}
      {step === 1 ? (
        <StepMethod
          url={checkedUrl}
          mode={mode}
          onChoose={setMode}
          onBack={() => setStep(0)}
          onNext={() => setStep(2)}
        />
      ) : null}
      {step === 2 && mode !== null ? (
        <StepFinish
          name={details.name.trim()}
          url={checkedUrl}
          mode={mode}
          onBack={() => setStep(1)}
          onCreated={(site) =>
            void navigate(site.connectionMode === "ssh" ? `/sites/${site.id}/connect` : `/sites/${site.id}`, {
              replace: true,
            })
          }
        />
      ) : null}
    </div>
  );
}
