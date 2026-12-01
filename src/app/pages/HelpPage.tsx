import { Search } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { useSearchParams } from "react-router";

import { PageHeader } from "@/components/PageHeader";
import { Input } from "@/components/ui/input";
import { GUIDE_STEPS, HOSTS, USUAL_PORT } from "@/features/connect/hosts";
import { GLOSSARY, TOPIC_STEPS, TOPICS } from "@/features/help/topics";

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mb-8">
      <h2 className="mb-3 text-lg font-semibold tracking-tight">{title}</h2>
      {children}
    </section>
  );
}

/** Whether `query` appears in any of the texts, ignoring case. An empty query matches. */
function matches(query: string, texts: string[]): boolean {
  const wanted = query.trim().toLocaleLowerCase();
  return wanted === "" || texts.some((text) => text.toLocaleLowerCase().includes(wanted));
}

export function HelpPage() {
  const { t } = useTranslation();
  const [params] = useSearchParams();
  const linked = params.get("topic");
  const [query, setQuery] = useState("");

  // An error message's "How to fix this" link opens its topic and scrolls to it.
  useEffect(() => {
    if (linked) {
      document.getElementById(`topic-${linked}`)?.scrollIntoView({ block: "start" });
    }
  }, [linked]);

  const topics = TOPICS.map((topic) => {
    const texts = [
      t(`help.topics.${topic.id}.title`),
      t(`help.topics.${topic.id}.intro`),
      ...TOPIC_STEPS.map((step) => t(`help.topics.${topic.id}.steps.${step}`)),
      ...topic.codes.map((code) => t(`errors.${code}.message`)),
    ];
    return { topic, shown: matches(query, texts) };
  }).filter((entry) => entry.shown);
  const words = GLOSSARY.filter((word) =>
    matches(query, [t(`help.glossary.${word}.term`), t(`help.glossary.${word}.meaning`)]),
  );
  const hosts = HOSTS.filter((host) =>
    matches(query, [
      t(`connect.server.hosts.${host}`),
      ...GUIDE_STEPS.map((step) => t(`connect.key.guide.${host}.${step}`)),
    ]),
  );
  const showChoose = matches(query, [t("help.sections.choose"), t("help.choose.pickSsh"), t("help.choose.pickPlugin")]);
  const nothing = topics.length === 0 && words.length === 0 && hosts.length === 0 && !showChoose;

  return (
    <div className="max-w-3xl">
      <PageHeader title={t("pages.help.title")} description={t("help.intro")} />
      <div className="relative mb-8">
        <Search
          className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground"
          aria-hidden="true"
        />
        <Input
          type="search"
          aria-label={t("help.search")}
          placeholder={t("help.search")}
          className="pl-8"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
      </div>
      {nothing ? <p className="text-sm text-muted-foreground">{t("help.noMatches")}</p> : null}

      {topics.length > 0 ? (
        <Section title={t("help.sections.problems")}>
          <div className="flex flex-col gap-2">
            {topics.map(({ topic }) => (
              <details
                key={topic.id}
                id={`topic-${topic.id}`}
                open={linked === topic.id || query.trim() !== "" || undefined}
                className="scroll-mt-4 rounded-lg border px-4 py-3 text-sm"
              >
                <summary className="cursor-pointer font-medium">{t(`help.topics.${topic.id}.title`)}</summary>
                <p className="mt-2">{t(`help.topics.${topic.id}.intro`)}</p>
                <ol className="mt-2 flex list-decimal flex-col gap-1 pl-5">
                  {TOPIC_STEPS.map((step) => (
                    <li key={step}>{t(`help.topics.${topic.id}.steps.${step}`)}</li>
                  ))}
                </ol>
                <p className="mt-3 text-xs font-medium text-muted-foreground">{t("help.messages")}</p>
                <ul className="mt-1 flex flex-col gap-1.5 text-muted-foreground">
                  {topic.codes.map((code) => (
                    <li key={code} id={`error-${code}`}>
                      <span className="text-foreground">{t(`errors.${code}.message`)}</span>
                      {t(`errors.${code}.hint`, { defaultValue: "" }) ? ` ${t(`errors.${code}.hint`)}` : null}
                    </li>
                  ))}
                </ul>
              </details>
            ))}
          </div>
        </Section>
      ) : null}

      {showChoose ? (
        <Section title={t("help.sections.choose")}>
          <div className="flex flex-col gap-3 text-sm">
            <p>{t("help.choose.intro")}</p>
            <div className="grid gap-3 sm:grid-cols-2">
              {(["ssh", "connector"] as const).map((mode) => (
                <div key={mode} className="rounded-lg border p-4">
                  <p className="font-medium">{t(`wizard.method.${mode}.title`)}</p>
                  <p className="text-xs text-muted-foreground">{t(`wizard.method.${mode}.tagline`)}</p>
                  <ul className="mt-2 list-disc pl-5">
                    <li>{t(`wizard.method.${mode}.point1`)}</li>
                    <li>{t(`wizard.method.${mode}.point2`)}</li>
                    <li>{t(`wizard.method.${mode}.needs`)}</li>
                  </ul>
                  <p className="mt-2 text-muted-foreground">{t(`wizard.method.${mode}.explain`)}</p>
                </div>
              ))}
            </div>
            <p>{t("help.choose.pickSsh")}</p>
            <p>{t("help.choose.pickPlugin")}</p>
          </div>
        </Section>
      ) : null}

      {hosts.length > 0 ? (
        <Section title={t("help.sections.hosts")}>
          <p className="mb-3 text-sm">{t("help.hosts.intro")}</p>
          <div className="flex flex-col gap-2">
            {hosts.map((host) => (
              <details
                key={host}
                className="rounded-lg border px-4 py-3 text-sm"
                open={query.trim() !== "" || undefined}
              >
                <summary className="cursor-pointer font-medium">{t(`connect.server.hosts.${host}`)}</summary>
                <ol className="mt-2 flex list-decimal flex-col gap-1 pl-5">
                  {GUIDE_STEPS.map((step) => (
                    <li key={step}>{t(`connect.key.guide.${host}.${step}`)}</li>
                  ))}
                </ol>
                <p className="mt-2 text-muted-foreground">{t("help.hosts.port", { port: USUAL_PORT[host] })}</p>
              </details>
            ))}
          </div>
        </Section>
      ) : null}

      {words.length > 0 ? (
        <Section title={t("help.sections.glossary")}>
          <dl className="grid grid-cols-[minmax(9rem,auto)_1fr] gap-x-6 gap-y-3 text-sm">
            {words.map((word) => (
              <div key={word} className="contents">
                <dt className="font-medium">{t(`help.glossary.${word}.term`)}</dt>
                <dd className="text-muted-foreground">{t(`help.glossary.${word}.meaning`)}</dd>
              </div>
            ))}
          </dl>
        </Section>
      ) : null}
    </div>
  );
}
