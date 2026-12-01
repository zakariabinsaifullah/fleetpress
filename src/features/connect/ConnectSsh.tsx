import { CircleCheck } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { Button } from "@/components/ui/button";
import type { ConnectionReport, ServerInfo, Site } from "@/lib/api";
import { cn } from "@/lib/utils";

import type { HostId } from "./hosts";
import { StepKey } from "./StepKey";
import { StepServer } from "./StepServer";
import { StepTrust } from "./StepTrust";
import { StepWordpress } from "./StepWordpress";
import { useStepFocus } from "./useStepFocus";

const STEPS = ["server", "trust", "key", "wordpress", "done"] as const;
type Step = (typeof STEPS)[number];

/** Connecting a site over SSH: server → trust → key → WordPress → done. */
export function ConnectSsh({ site: initial }: { site: Site }) {
  const { t } = useTranslation();
  const [site, setSite] = useState(initial);
  const [step, setStep] = useState<Step>("server");
  const [host, setHost] = useState<HostId>("cpanel");
  const [info, setInfo] = useState<ServerInfo | null>(null);
  const [report, setReport] = useState<ConnectionReport | null>(null);
  const current = STEPS.indexOf(step);
  const focusArea = useStepFocus<HTMLDivElement>(step);

  return (
    <div ref={focusArea}>
      <ol className="mb-8 flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
        {STEPS.map((name, index) => (
          <li key={name} className="flex items-center gap-3" aria-current={index === current ? "step" : undefined}>
            <span
              className={cn(
                "flex size-6 items-center justify-center rounded-full border text-xs font-medium tabular-nums",
                index <= current ? "border-primary bg-primary text-primary-foreground" : "text-muted-foreground",
              )}
            >
              {index + 1}
            </span>
            <span className={index === current ? "font-medium" : "text-muted-foreground"}>
              {t(`connect.steps.${name}`)}
            </span>
            {index < STEPS.length - 1 ? <span className="h-px w-6 bg-border" aria-hidden="true" /> : null}
          </li>
        ))}
      </ol>

      {step === "server" ? (
        <StepServer
          site={site}
          host={host}
          onHostChange={setHost}
          onSaved={(saved) => {
            setSite(saved);
            setStep("trust");
          }}
        />
      ) : null}
      {step === "trust" ? (
        <StepTrust site={site} onBack={() => setStep("server")} onTrusted={() => setStep("key")} />
      ) : null}
      {step === "key" ? (
        <StepKey
          site={site}
          host={host}
          onBack={() => setStep("trust")}
          onLoggedIn={(found) => {
            setInfo(found);
            setStep("wordpress");
          }}
        />
      ) : null}
      {step === "wordpress" && info ? (
        <StepWordpress
          site={site}
          info={info}
          onInfo={setInfo}
          onBack={() => setStep("key")}
          onConnected={(result, connected) => {
            setReport(result);
            setSite(connected);
            setStep("done");
          }}
        />
      ) : null}
      {step === "done" && report ? (
        <div className="flex flex-col items-start gap-4 rounded-xl border p-6">
          <CircleCheck className="size-8 text-success" aria-hidden="true" />
          <h2 className="text-lg font-medium">{t("connect.done.heading", { name: site.name })}</h2>
          <p className="text-sm text-muted-foreground">
            {t("connect.done.versions", { wp: report.wpVersion, php: report.phpVersion })}{" "}
            {site.updatesCount > 0
              ? t("connect.done.updates", { count: site.updatesCount })
              : t("connect.done.noUpdates")}
          </p>
          <Button asChild>
            <Link to={`/sites/${site.id}`}>{t("connect.done.finish")}</Link>
          </Button>
        </div>
      ) : null}
    </div>
  );
}
