import { ArrowLeft, Bot, Gauge, MessageCircleQuestion, Search, Square, Undo2 } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Mono } from "@/components/Mono";
import { Panel } from "@/components/Panel";
import { LoadingBlocks } from "@/components/Skeleton";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import type { AiChange, AiMessage, AiRisk, AiSessionDetail, AiSessionKind, AiSessionStatus, Site } from "@/lib/api";
import { formatDateTime } from "@/lib/format";
import { cn } from "@/lib/utils";

import { useAiAction, useAiEvents, useAiSession, useAiSessions, useStartAiSession } from "./queries";

const RISK_TONE: Record<AiRisk, string> = {
  low: "bg-success-muted text-success-text",
  medium: "bg-warning-muted text-warning-text",
  high: "bg-danger-muted text-danger-text",
};
const WORKING: readonly AiSessionStatus[] = ["running", "applying"];

/** The site's AI tab: start a Speed, SEO or Ask session, or open an earlier one. */
export function AiTab({ site }: { site: Site }) {
  const { t, i18n } = useTranslation();
  const [open, setOpen] = useState<string | null>(null);
  const [question, setQuestion] = useState("");
  const sessions = useAiSessions(site.id);
  const start = useStartAiSession(site.id);
  useAiEvents(site.id);

  if (open) {
    return <SessionView sessionId={open} onBack={() => setOpen(null)} />;
  }
  const begin = (kind: AiSessionKind, text: string | null) =>
    start.mutate({ kind, question: text }, { onSuccess: (session) => setOpen(session.id) });
  const ask = (event: FormEvent) => {
    event.preventDefault();
    if (question.trim() !== "" && !start.isPending) {
      begin("ask", question.trim());
      setQuestion("");
    }
  };
  const disabled = start.isPending || site.connectionStatus === "pending";

  return (
    <div className="flex flex-col gap-4">
      <p className="text-sm text-muted-foreground">{t("ai.intro")}</p>
      <div className="grid gap-3 md:grid-cols-2">
        <StartCard
          icon={Gauge}
          title={t("ai.speed.title")}
          text={t("ai.speed.text")}
          action={t("ai.speed.start")}
          disabled={disabled}
          onStart={() => begin("speed", null)}
        />
        <StartCard
          icon={Search}
          title={t("ai.seo.title")}
          text={t("ai.seo.text")}
          action={t("ai.seo.start")}
          disabled={disabled}
          onStart={() => begin("seo", null)}
        />
      </div>
      <Panel title={t("ai.ask.title")}>
        <form onSubmit={ask} className="flex flex-col gap-2">
          <Textarea
            aria-label={t("ai.ask.title")}
            placeholder={t("ai.ask.placeholder")}
            value={question}
            maxLength={4000}
            onChange={(event) => setQuestion(event.target.value)}
          />
          <div className="flex justify-end">
            <Button type="submit" disabled={disabled || question.trim() === ""}>
              <MessageCircleQuestion aria-hidden="true" />
              {t("ai.ask.send")}
            </Button>
          </div>
        </form>
      </Panel>
      {start.error ? <ErrorNote error={start.error} /> : null}
      {start.error ? (
        <p className="text-sm">
          <Link to="/settings" className="underline">
            {t("ai.openSettings")}
          </Link>
        </p>
      ) : null}

      <Panel title={t("ai.earlier")}>
        {sessions.isPending ? <LoadingBlocks count={2} /> : null}
        {sessions.data?.length === 0 ? <p className="text-sm text-muted-foreground">{t("ai.none")}</p> : null}
        <ul className="divide-y">
          {sessions.data?.map((session) => (
            <li key={session.id}>
              <button
                type="button"
                onClick={() => setOpen(session.id)}
                className="flex w-full items-center justify-between gap-3 py-2.5 text-left text-sm outline-none hover:underline focus-visible:ring-3 focus-visible:ring-ring/50"
              >
                <span>
                  <span className="font-medium">{t(`ai.kind.${session.kind}`)}</span>{" "}
                  <span className="text-muted-foreground">{formatDateTime(session.createdAt, i18n.language)}</span>
                </span>
                <Badge variant="secondary">{t(`ai.status.${session.status}`)}</Badge>
              </button>
            </li>
          ))}
        </ul>
      </Panel>
    </div>
  );
}

function StartCard(props: {
  icon: typeof Gauge;
  title: string;
  text: string;
  action: string;
  disabled: boolean;
  onStart: () => void;
}) {
  const Icon = props.icon;
  return (
    <section className="flex flex-col items-start gap-3 rounded-xl border p-5">
      <h2 className="flex items-center gap-2 text-sm font-medium">
        <Icon className="size-4 text-primary" aria-hidden="true" />
        {props.title}
      </h2>
      <p className="text-sm text-muted-foreground">{props.text}</p>
      <Button variant="outline" disabled={props.disabled} onClick={props.onStart}>
        {props.action}
      </Button>
    </section>
  );
}

function SessionView({ sessionId, onBack }: { sessionId: string; onBack: () => void }) {
  const { t } = useTranslation();
  const detail = useAiSession(sessionId);
  const actions = useAiAction(sessionId);
  const [followUp, setFollowUp] = useState("");

  if (!detail.data) {
    return detail.error ? <ErrorNote error={detail.error} /> : <LoadingBlocks />;
  }
  const { session } = detail.data;
  const working = WORKING.includes(session.status);
  const actionError = [actions.approve, actions.decline, actions.stop, actions.ask, actions.undo].find(
    (action) => action.error,
  )?.error;

  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Button variant="outline" size="sm" onClick={onBack}>
          <ArrowLeft aria-hidden="true" />
          {t("common.back")}
        </Button>
        <div className="flex items-center gap-2">
          <span className="text-sm font-medium">{t(`ai.kind.${session.kind}`)}</span>
          <Badge variant="secondary">{t(`ai.status.${session.status}`)}</Badge>
          {working ? (
            <Button size="sm" variant="outline" disabled={actions.stop.isPending} onClick={() => actions.stop.mutate()}>
              <Square aria-hidden="true" />
              {t("ai.stop")}
            </Button>
          ) : null}
        </div>
      </div>
      {session.error ? (
        <p className="rounded-lg bg-danger-muted p-3 text-sm text-danger-text">{session.error}</p>
      ) : null}

      <Messages detail={detail.data} />

      {session.plan ? (
        <Panel title={t("ai.plan.title")}>
          <p className="mb-3 text-sm">{session.plan.summary}</p>
          <ol className="flex flex-col gap-2">
            {session.plan.steps.map((step, index) => (
              <li key={step.id} className="rounded-lg border p-3 text-sm">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="font-medium">
                    {index + 1}. {step.title}
                  </span>
                  <span className={cn("rounded-md px-2 py-0.5 text-xs", RISK_TONE[step.risk])}>
                    {t(`ai.plan.risk.${step.risk}`)}
                  </span>
                </div>
                {step.target ? <Mono className="mt-1 block text-xs text-muted-foreground">{step.target}</Mono> : null}
                {step.why ? <p className="mt-1 text-muted-foreground">{step.why}</p> : null}
              </li>
            ))}
          </ol>
          {session.status === "waiting_approval" ? (
            <div className="mt-4 flex flex-wrap items-center gap-2">
              <Button disabled={actions.approve.isPending} onClick={() => actions.approve.mutate()}>
                {t("ai.plan.approve")}
              </Button>
              <Button variant="outline" disabled={actions.decline.isPending} onClick={() => actions.decline.mutate()}>
                {t("ai.plan.decline")}
              </Button>
              <span className="text-sm text-muted-foreground">{t("ai.plan.safety")}</span>
            </div>
          ) : null}
        </Panel>
      ) : null}

      {detail.data.changes.length > 0 ? (
        <Panel title={t("ai.changes.title")}>
          <ul className="flex flex-col gap-2">
            {detail.data.changes.map((change) => (
              <ChangeRow
                key={change.id}
                change={change}
                busy={actions.undo.isPending || working}
                onUndo={() => actions.undo.mutate(change.id)}
              />
            ))}
          </ul>
        </Panel>
      ) : null}

      {session.report ? (
        <Panel title={t("ai.report.title")}>
          <p className="text-sm">{session.report.summary}</p>
          {session.report.next_steps.length > 0 ? (
            <>
              <h3 className="mt-3 text-sm font-medium">{t("ai.report.next")}</h3>
              <ul className="mt-1 list-disc pl-5 text-sm">
                {session.report.next_steps.map((step) => (
                  <li key={step}>{step}</li>
                ))}
              </ul>
            </>
          ) : null}
        </Panel>
      ) : null}

      {session.kind === "ask" && !working ? (
        <form
          className="flex flex-col gap-2"
          onSubmit={(event) => {
            event.preventDefault();
            if (followUp.trim() !== "" && !actions.ask.isPending) {
              actions.ask.mutate(followUp.trim());
              setFollowUp("");
            }
          }}
        >
          <Textarea
            aria-label={t("ai.ask.followUp")}
            placeholder={t("ai.ask.followUp")}
            value={followUp}
            maxLength={4000}
            onChange={(event) => setFollowUp(event.target.value)}
          />
          <div className="flex justify-end">
            <Button type="submit" disabled={followUp.trim() === "" || actions.ask.isPending}>
              {t("ai.ask.send")}
            </Button>
          </div>
        </form>
      ) : null}
      {actionError ? <ErrorNote error={actionError} /> : null}
    </div>
  );
}

function Messages({ detail }: { detail: AiSessionDetail }) {
  const { t } = useTranslation();
  const shown = detail.messages.filter((message) => message.kind !== "tool_call");
  return (
    <ol aria-live="polite" className="flex flex-col gap-2 rounded-lg bg-muted/40 p-3 text-sm">
      {shown.map((message) => (
        <MessageLine key={message.id} message={message} />
      ))}
      {WORKING.includes(detail.session.status) ? (
        <li className="flex items-center gap-2 text-muted-foreground">
          <Bot className="size-4 animate-pulse" aria-hidden="true" />
          {t("ai.working")}
        </li>
      ) : null}
    </ol>
  );
}

function MessageLine({ message }: { message: AiMessage }) {
  const { t } = useTranslation();
  switch (message.kind) {
    case "user":
      return (
        <li className="self-end rounded-lg bg-primary/10 px-3 py-2 whitespace-pre-wrap">{message.content.text}</li>
      );
    case "text":
      return <li className="whitespace-pre-wrap">{message.content.text}</li>;
    case "tool_result":
      return (
        <li>
          <details className="text-muted-foreground">
            <summary className="cursor-pointer text-xs">
              {message.content.ok
                ? t("ai.tool.ok", { name: message.content.name ?? "" })
                : t("ai.tool.failed", { name: message.content.name ?? "" })}
            </summary>
            <pre className="mt-1 max-h-60 overflow-y-auto rounded-md bg-background/60 p-2 font-mono text-xs break-words whitespace-pre-wrap">
              {message.content.text}
            </pre>
          </details>
        </li>
      );
    default:
      return <li className="text-muted-foreground">{message.content.text}</li>;
  }
}

function ChangeRow({ change, busy, onUndo }: { change: AiChange; busy: boolean; onUndo: () => void }) {
  const { t } = useTranslation();
  return (
    <li className="rounded-lg border p-3 text-sm">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span>{change.summary}</span>
        {change.status === "applied" ? (
          <Button size="sm" variant="outline" disabled={busy} onClick={onUndo}>
            <Undo2 aria-hidden="true" />
            {t("ai.changes.undo")}
          </Button>
        ) : (
          <Badge variant="secondary">{t(`ai.changes.status.${change.status}`)}</Badge>
        )}
      </div>
      {change.diff ? (
        <details className="mt-1">
          <summary className="cursor-pointer text-xs text-muted-foreground">{t("ai.changes.diff")}</summary>
          <pre className="mt-1 max-h-60 overflow-y-auto rounded-md bg-muted/40 p-2 font-mono text-xs whitespace-pre-wrap">
            {change.diff}
          </pre>
        </details>
      ) : null}
    </li>
  );
}
