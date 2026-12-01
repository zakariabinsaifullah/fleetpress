import { CircleCheck, Circle, PartyPopper } from "lucide-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useNavigate } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { LoadingBlocks } from "@/components/Skeleton";
import { LANGUAGES, type Language, setLanguage } from "@/i18n";
import { setupStage } from "@/features/onboarding/setup";
import { useRuns, useStartRun } from "@/features/runs/queries";
import { FIRST_OPTIONS, pick } from "@/features/runs/selection";
import { useSettings, useUpdateSettings } from "@/features/settings/useSettings";
import { useSites } from "@/features/sites/queries";
import { cn } from "@/lib/utils";

function Panel({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mx-auto max-w-xl rounded-xl border p-8">
      <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
      <div className="mt-4 flex flex-col gap-4 text-sm">{children}</div>
    </section>
  );
}

const MILESTONES = ["addSite", "connect", "check"] as const;

/** First-run setup: welcome → language → first site → first check → done. Can be skipped at any point. */
export function WelcomePage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const settings = useSettings();
  const update = useUpdateSettings();
  const sites = useSites();
  const runs = useRuns();
  const start = useStartRun();
  const [chosen, setIntro] = useState<"welcome" | "language" | null>("welcome");
  // Someone coming back to finish setup starts at the checklist.
  const intro = (sites.data?.length ?? 0) > 0 ? null : chosen;

  const finish = () => update.mutate({ onboardingDone: true }, { onSuccess: () => void navigate("/") });
  const skip = (
    <button
      type="button"
      className="rounded-sm text-sm text-muted-foreground underline-offset-4 outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
      onClick={finish}
      disabled={update.isPending}
    >
      {t("welcome.skip")}
    </button>
  );
  const chooseLanguage = (language: Language) => {
    void setLanguage(language);
    update.mutate({ language });
  };

  if (intro === "welcome") {
    return (
      <Panel title={t("welcome.title")}>
        <p>{t("welcome.intro")}</p>
        <p className="text-muted-foreground">{t("welcome.steps")}</p>
        <div className="mt-2 flex items-center gap-4">
          <Button size="lg" onClick={() => setIntro("language")}>
            {t("welcome.start")}
          </Button>
          {skip}
        </div>
      </Panel>
    );
  }

  if (intro === "language") {
    return (
      <Panel title={t("welcome.languageTitle")}>
        <p className="text-muted-foreground">{t("welcome.languageIntro")}</p>
        <div role="group" aria-label={t("settings.language.label")} className="flex gap-2">
          {LANGUAGES.map((language) => (
            <Button
              key={language}
              size="lg"
              variant={settings.data?.language === language ? "default" : "outline"}
              aria-pressed={settings.data?.language === language}
              onClick={() => chooseLanguage(language)}
            >
              {t(`languages.${language}`)}
            </Button>
          ))}
        </div>
        <div className="mt-2 flex items-center gap-4">
          <Button size="lg" onClick={() => setIntro(null)}>
            {t("common.next")}
          </Button>
          {skip}
        </div>
      </Panel>
    );
  }

  if (!sites.data || !runs.data) {
    return <LoadingBlocks count={2} className="mx-auto max-w-xl" />;
  }
  const stage = setupStage(sites.data, runs.data);

  if (stage.stage === "done") {
    return (
      <Panel title={t("welcome.doneTitle")}>
        <PartyPopper className="size-8 text-primary" aria-hidden="true" />
        <p>{t("welcome.doneIntro")}</p>
        <ul className="list-disc pl-5 text-muted-foreground">
          <li>{t("welcome.doneDashboard")}</li>
          <li>{t("welcome.doneRuns")}</li>
          <li>{t("welcome.doneHelp")}</li>
        </ul>
        <div className="mt-2 flex flex-wrap items-center gap-4">
          <Button size="lg" disabled={update.isPending} onClick={finish}>
            {t("welcome.toDashboard")}
          </Button>
          <Button variant="outline" asChild>
            <Link to={`/runs/${stage.runId}`}>{t("welcome.seeResults")}</Link>
          </Button>
        </div>
        {update.error ? <ErrorNote error={update.error} /> : null}
      </Panel>
    );
  }

  const current = stage.stage === "checking" ? "check" : stage.stage;
  const position = MILESTONES.indexOf(current);
  let action: ReactNode;
  if (stage.stage === "addSite") {
    action = (
      <Button size="lg" asChild>
        <Link to="/sites/new">{t("welcome.addSite")}</Link>
      </Button>
    );
  } else if (stage.stage === "connect") {
    action = (
      <Button size="lg" asChild>
        <Link to={`/sites/${stage.site.id}/connect`}>{t("welcome.connect", { name: stage.site.name })}</Link>
      </Button>
    );
  } else if (stage.stage === "checking") {
    action = (
      <Button size="lg" variant="outline" asChild>
        <Link to={`/runs/${stage.runId}`}>{t("runs.new.viewActive")}</Link>
      </Button>
    );
  } else {
    action = (
      <Button
        size="lg"
        disabled={start.isPending}
        onClick={() =>
          start.mutate(
            { siteIds: pick(sites.data ?? []), options: FIRST_OPTIONS },
            { onSuccess: (run) => void navigate(`/runs/${run.id}`) },
          )
        }
      >
        {t("welcome.runCheck")}
      </Button>
    );
  }

  return (
    <Panel title={t("welcome.progressTitle")}>
      <ol className="flex flex-col gap-3">
        {MILESTONES.map((milestone, index) => {
          const done = index < position;
          const Icon = done ? CircleCheck : Circle;
          return (
            <li
              key={milestone}
              aria-current={index === position ? "step" : undefined}
              className={cn("flex items-start gap-3", index > position && "text-muted-foreground")}
            >
              <Icon className={cn("mt-0.5 size-5 shrink-0", done && "text-success")} aria-hidden="true" />
              <span>
                <span className="block font-medium">{t(`welcome.milestone.${milestone}`)}</span>
                {index === position ? (
                  <span className="mt-0.5 block text-muted-foreground">{t(`welcome.milestoneHint.${milestone}`)}</span>
                ) : null}
              </span>
            </li>
          );
        })}
      </ol>
      <div className="mt-2 flex flex-wrap items-center gap-4">
        {action}
        {skip}
      </div>
      {start.error ? <ErrorNote error={start.error} /> : null}
      {update.error ? <ErrorNote error={update.error} /> : null}
    </Panel>
  );
}
