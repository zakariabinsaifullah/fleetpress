import { TriangleAlert } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { helpLink } from "@/features/help/topics";

import { toAppError } from "@/lib/api";

/** Shows a failed action in plain words, with a next step and optional technical details. */
export function ErrorNote({ error }: { error: unknown }) {
  const { t } = useTranslation();
  const { code, message, hint, detail } = toAppError(error);
  // Translate by code; fall back to the English text the backend sent.
  const text = t(`errors.${code}.message`, { defaultValue: message });
  const nextStep = t(`errors.${code}.hint`, { defaultValue: hint ?? "" });
  const link = helpLink(code);

  return (
    <div role="alert" className="flex gap-3 rounded-lg border border-destructive/40 bg-destructive/5 px-4 py-3 text-sm">
      <TriangleAlert className="mt-0.5 size-4 shrink-0 text-destructive" aria-hidden="true" />
      <div className="min-w-0">
        <p className="font-medium">{text}</p>
        {nextStep ? <p className="mt-1 text-muted-foreground">{nextStep}</p> : null}
        {link ? (
          <Link
            to={link}
            className="mt-1 inline-block rounded-sm text-muted-foreground underline underline-offset-4 outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
          >
            {t("help.fix")}
          </Link>
        ) : null}
        {detail ? (
          <details className="mt-2 text-muted-foreground">
            <summary className="cursor-pointer">{t("common.technicalDetails")}</summary>
            <pre className="mt-1 font-mono text-xs break-words whitespace-pre-wrap">{detail}</pre>
          </details>
        ) : null}
      </div>
    </div>
  );
}
