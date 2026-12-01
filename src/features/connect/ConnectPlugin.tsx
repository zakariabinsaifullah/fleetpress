import { useMutation, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Download, ExternalLink, TriangleAlert } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Field } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { api, type AdminPage, type ConnectionReport, type Site } from "@/lib/api";
import { cn } from "@/lib/utils";

import { useStepFocus } from "./useStepFocus";

const STEPS = ["install", "code", "done"] as const;
type Step = (typeof STEPS)[number];

/** Connecting a site with the Connector plugin: install the plugin → type the pairing code → done. */
export function ConnectPlugin({ site: initial }: { site: Site }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [site, setSite] = useState(initial);
  // A site that was paired before starts at the code step: the plugin is already there.
  const [step, setStep] = useState<Step>(initial.connectorVersion ? "code" : "install");
  const [code, setCode] = useState("");
  const [report, setReport] = useState<ConnectionReport | null>(null);
  // The code works once. After it was accepted, a failed test is retried without it.
  const [paired, setPaired] = useState(false);
  const current = STEPS.indexOf(step);
  const focusArea = useStepFocus<HTMLDivElement>(step);

  const save = useMutation({ mutationFn: api.saveConnectorPlugin });
  const open = useMutation({ mutationFn: (page: AdminPage) => api.openSiteAdmin(site.id, page) });
  const pair = useMutation({
    mutationFn: async (typed: string) => {
      if (!paired) {
        await api.connectorPair(site.id, typed);
        setPaired(true);
      }
      const tested = await api.testSiteConnection(site.id);
      // The updates list is a bonus: a failure there must not undo a working connection.
      const connected = await api.refreshSiteInventory(site.id).catch(() => api.getSite(site.id));
      return { tested, connected };
    },
    onSuccess: ({ tested, connected }) => {
      queryClient.setQueryData(["sites", connected.id], connected);
      void queryClient.invalidateQueries({ queryKey: ["sites"], exact: true });
      setReport(tested);
      setSite(connected);
      setStep("done");
    },
  });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    pair.mutate(code);
  };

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
              {t(`connect.plugin.steps.${name}`)}
            </span>
            {index < STEPS.length - 1 ? <span className="h-px w-6 bg-border" aria-hidden="true" /> : null}
          </li>
        ))}
      </ol>

      {step === "install" ? (
        <div className="flex flex-col gap-5">
          <div>
            <h2 className="text-lg font-medium">{t("connect.plugin.install.heading")}</h2>
            <p className="mt-1 text-sm text-muted-foreground">{t("connect.plugin.install.intro")}</p>
          </div>
          <ol className="flex flex-col gap-4">
            <li className="flex flex-col items-start gap-3 rounded-xl border p-5 text-sm">
              <p>{t("connect.plugin.install.step1")}</p>
              <Button type="button" variant="outline" disabled={save.isPending} onClick={() => save.mutate()}>
                <Download aria-hidden="true" />
                {t("connect.plugin.install.save")}
              </Button>
              {save.data ? (
                <p role="status" className="flex items-start gap-2 text-muted-foreground">
                  <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
                  {t("connect.plugin.install.saved", { name: save.data.fileName })}
                </p>
              ) : null}
              {save.error ? <ErrorNote error={save.error} /> : null}
            </li>
            <li className="flex flex-col items-start gap-3 rounded-xl border p-5 text-sm">
              <p>{t("connect.plugin.install.step2")}</p>
              <Button type="button" variant="outline" onClick={() => open.mutate("uploadPlugin")}>
                <ExternalLink aria-hidden="true" />
                {t("connect.plugin.install.openUpload")}
              </Button>
            </li>
          </ol>
          {open.error ? <ErrorNote error={open.error} /> : null}
          <div className="flex justify-end">
            <Button type="button" onClick={() => setStep("code")}>
              {t("connect.plugin.install.next")}
            </Button>
          </div>
        </div>
      ) : null}

      {step === "code" ? (
        <form onSubmit={submit} className="flex flex-col gap-5">
          <div>
            <h2 className="text-lg font-medium">{t("connect.plugin.code.heading")}</h2>
            <p className="mt-1 text-sm text-muted-foreground">{t("connect.plugin.code.intro")}</p>
          </div>
          <div>
            <Button type="button" variant="outline" onClick={() => open.mutate("fleetpressTools")}>
              <ExternalLink aria-hidden="true" />
              {t("connect.plugin.code.openTools")}
            </Button>
          </div>
          {paired ? (
            <p role="status" className="flex items-start gap-2 text-sm">
              <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
              {t("connect.plugin.code.pairedTestFailed")}
            </p>
          ) : null}
          <div className={paired ? "hidden" : "max-w-xs"}>
            <Field
              label={t("connect.plugin.code.label")}
              hint={t("connect.plugin.code.hint")}
              className="font-mono tracking-widest uppercase"
              maxLength={12}
              autoCapitalize="characters"
              value={code}
              onChange={(event) => {
                pair.reset();
                setCode(event.target.value);
              }}
            />
          </div>
          {pair.isPending ? (
            <p role="status" className="text-sm text-muted-foreground">
              {t("connect.plugin.code.connecting")}
            </p>
          ) : null}
          {open.error ? <ErrorNote error={open.error} /> : null}
          {pair.error ? <ErrorNote error={pair.error} /> : null}
          <div className="flex justify-between gap-2">
            <Button type="button" variant="outline" onClick={() => setStep("install")}>
              {t("common.back")}
            </Button>
            <Button type="submit" disabled={pair.isPending || (!paired && code.trim() === "")}>
              {paired ? t("connect.plugin.code.testAgain") : t("connect.plugin.code.submit")}
            </Button>
          </div>
        </form>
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
          {report.capabilities.rescue ? (
            <p className="flex items-start gap-2 text-sm">
              <CircleCheck className="mt-0.5 size-4 shrink-0 text-success" aria-hidden="true" />
              {t("connect.plugin.done.rescueReady")}
            </p>
          ) : (
            <p className="flex items-start gap-2 text-sm text-warning-text">
              <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {t("connect.plugin.done.rescueMissing")}
            </p>
          )}
          {report.capabilities.dbBackup ? null : (
            <p className="flex items-start gap-2 text-sm text-warning-text">
              <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {t("connect.plugin.done.dbBackupMissing")}
            </p>
          )}
          <Button asChild>
            <Link to={`/sites/${site.id}`}>{t("connect.done.finish")}</Link>
          </Button>
        </div>
      ) : null}
    </div>
  );
}
