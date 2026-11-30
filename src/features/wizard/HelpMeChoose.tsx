import { Lightbulb } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Button } from "@/components/ui/button";
import type { ConnectionMode } from "@/lib/api";

import { recommendMode, type HelperAnswers } from "./recommend";

interface QuestionProps<T extends string> {
  question: string;
  options: readonly { value: T; label: string }[];
  value: T | null;
  onChange: (value: T) => void;
}

function Question<T extends string>({ question, options, value, onChange }: QuestionProps<T>) {
  return (
    <fieldset className="flex flex-wrap items-center justify-between gap-3">
      <legend className="float-left text-sm">{question}</legend>
      <div className="flex gap-1.5">
        {options.map((option) => (
          <Button
            key={option.value}
            type="button"
            size="sm"
            variant={value === option.value ? "default" : "outline"}
            aria-pressed={value === option.value}
            onClick={() => onChange(option.value)}
          >
            {option.label}
          </Button>
        ))}
      </div>
    </fieldset>
  );
}

interface HelpMeChooseProps {
  /** Tells the parent what is suggested, so it can mark that card. `null` clears it. */
  onRecommend: (mode: ConnectionMode | null) => void;
  /** Picks the suggested method. The user can still choose the other card. */
  onUse: (mode: ConnectionMode) => void;
}

type YesNo = "yes" | "no";

/** Three plain questions that end in a suggestion with a one-line reason. */
export function HelpMeChoose({ onRecommend, onUse }: HelpMeChooseProps) {
  const { t } = useTranslation();
  const [hasSsh, setHasSsh] = useState<HelperAnswers["hasSsh"] | null>(null);
  const [wantsRescue, setWantsRescue] = useState<YesNo | null>(null);
  const [canInstall, setCanInstall] = useState<YesNo | null>(null);

  const yesNo = [
    { value: "yes", label: t("common.yes") },
    { value: "no", label: t("common.no") },
  ] as const;
  const answered = hasSsh !== null && wantsRescue !== null && canInstall !== null;
  const suggestion = answered
    ? recommendMode({ hasSsh, wantsRescue: wantsRescue === "yes", canInstallPlugins: canInstall === "yes" })
    : null;

  /** Records an answer and reports the suggestion that results from it. */
  const answer = (next: { ssh?: typeof hasSsh; rescue?: YesNo; install?: YesNo }) => {
    const ssh = next.ssh ?? hasSsh;
    const rescue = next.rescue ?? wantsRescue;
    const install = next.install ?? canInstall;
    if (next.ssh) setHasSsh(next.ssh);
    if (next.rescue) setWantsRescue(next.rescue);
    if (next.install) setCanInstall(next.install);
    const complete = ssh !== null && rescue !== null && install !== null;
    onRecommend(
      complete
        ? recommendMode({ hasSsh: ssh, wantsRescue: rescue === "yes", canInstallPlugins: install === "yes" }).mode
        : null,
    );
  };

  return (
    <div className="flex flex-col gap-4 rounded-xl border bg-muted/30 p-5">
      <Question
        question={t("wizard.helper.q1")}
        options={[...yesNo, { value: "notSure", label: t("common.notSure") }]}
        value={hasSsh}
        onChange={(ssh) => answer({ ssh })}
      />
      {hasSsh === "notSure" ? <p className="text-xs text-muted-foreground">{t("wizard.helper.notSureTip")}</p> : null}
      <Question
        question={t("wizard.helper.q2")}
        options={yesNo}
        value={wantsRescue}
        onChange={(rescue) => answer({ rescue })}
      />
      <Question
        question={t("wizard.helper.q3")}
        options={yesNo}
        value={canInstall}
        onChange={(install) => answer({ install })}
      />

      {suggestion ? (
        <div role="status" className="flex items-start gap-3 border-t pt-4 text-sm">
          <Lightbulb className="mt-0.5 size-4 shrink-0 text-amber-600" aria-hidden="true" />
          <div className="flex-1">
            <p className="font-medium">{t("wizard.helper.suggestion")}</p>
            <p className="mt-1 text-muted-foreground">{t(`wizard.helper.reason.${suggestion.reason}`)}</p>
          </div>
          {suggestion.mode ? (
            <Button type="button" size="sm" onClick={() => suggestion.mode && onUse(suggestion.mode)}>
              {t("wizard.helper.useThis")}
            </Button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
