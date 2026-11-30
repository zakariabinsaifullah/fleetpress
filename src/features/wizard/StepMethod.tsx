import { Check, CircleHelp, Plug, Terminal } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { CONNECTION_MODES, type ConnectionMode } from "@/lib/api";
import { cn } from "@/lib/utils";

import { HelpMeChoose } from "./HelpMeChoose";
import { needsHttpsForPlugin } from "./url";

interface StepMethodProps {
  /** The checked, normalized site address. */
  url: string;
  mode: ConnectionMode | null;
  onChoose: (mode: ConnectionMode) => void;
  onBack: () => void;
  onNext: () => void;
}

const ICONS = { ssh: Terminal, connector: Plug } as const;
const POINTS = ["point1", "point2", "setup", "needs"] as const;

/** Step 2: the two connection methods side by side, in plain words. */
export function StepMethod({ url, mode, onChoose, onBack, onNext }: StepMethodProps) {
  const { t } = useTranslation();
  const [helping, setHelping] = useState(false);
  const [recommended, setRecommended] = useState<ConnectionMode | null>(null);
  const pluginBlocked = needsHttpsForPlugin(url);

  return (
    <div className="flex flex-col gap-5">
      <div>
        <h2 className="text-lg font-medium">{t("wizard.method.heading")}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{t("wizard.method.intro")}</p>
      </div>

      <div className="grid gap-4 sm:grid-cols-2">
        {CONNECTION_MODES.map((option) => {
          const Icon = ICONS[option];
          const chosen = mode === option;
          const blocked = option === "connector" && pluginBlocked;
          return (
            <section
              key={option}
              className={cn(
                "flex flex-col gap-3 rounded-xl border p-5",
                chosen && "border-primary ring-2 ring-primary/20",
              )}
            >
              {recommended === option ? <Badge className="self-start">{t("wizard.method.recommended")}</Badge> : null}
              <div className="flex items-center gap-2">
                <Icon className="size-5 shrink-0" aria-hidden="true" />
                <h3 className="font-medium">{t(`wizard.method.${option}.title`)}</h3>
                <span title={t(`wizard.method.${option}.explain`)} className="text-muted-foreground">
                  <CircleHelp className="size-4" aria-hidden="true" />
                  <span className="sr-only">{t(`wizard.method.${option}.explain`)}</span>
                </span>
              </div>
              <p className="text-sm font-medium text-muted-foreground">{t(`wizard.method.${option}.tagline`)}</p>
              <ul className="flex flex-1 flex-col gap-1.5 text-sm">
                {POINTS.map((point) => (
                  <li key={point} className="flex items-start gap-2">
                    <Check className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
                    {t(`wizard.method.${option}.${point}`)}
                  </li>
                ))}
              </ul>
              {blocked ? (
                <p className="text-xs text-amber-700 dark:text-amber-400">{t("wizard.method.needsHttps")}</p>
              ) : null}
              <Button
                type="button"
                variant={chosen ? "default" : "outline"}
                aria-pressed={chosen}
                disabled={blocked}
                onClick={() => onChoose(option)}
              >
                {chosen ? t("wizard.method.chosen") : t("wizard.method.choose")}
              </Button>
            </section>
          );
        })}
      </div>

      <div>
        <Button type="button" variant="ghost" aria-expanded={helping} onClick={() => setHelping(!helping)}>
          <CircleHelp aria-hidden="true" />
          {helping ? t("wizard.helper.close") : t("wizard.helper.open")}
        </Button>
        {helping ? (
          <div className="mt-3">
            <HelpMeChoose
              onRecommend={setRecommended}
              onUse={(suggested) => {
                if (!(suggested === "connector" && pluginBlocked)) onChoose(suggested);
              }}
            />
          </div>
        ) : null}
      </div>

      <div className="flex justify-between gap-2">
        <Button type="button" variant="outline" onClick={onBack}>
          {t("common.back")}
        </Button>
        <Button type="button" disabled={mode === null} onClick={onNext}>
          {t("common.next")}
        </Button>
      </div>
    </div>
  );
}
