import { useMutation } from "@tanstack/react-query";
import { CircleCheck, TriangleAlert } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Field } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { api, type UrlCheck } from "@/lib/api";

interface StepDetailsProps {
  name: string;
  url: string;
  onChange: (values: { name: string; url: string }) => void;
  /** Called with the checked address when the user may move on. */
  onNext: (check: UrlCheck) => void;
}

/** Which message describes what the address check found. `null` means all is well. */
function concernKey(
  check: UrlCheck,
): "duplicate" | "timeout" | "unreachable" | "tls" | "httpError" | "notWordpress" | null {
  if (check.duplicate) return "duplicate";
  if (check.probe.problem) return check.probe.problem;
  return check.probe.looksLikeWordpress ? null : "notWordpress";
}

/** Step 1: the site's name and address. The address is checked from the backend. */
export function StepDetails({ name, url, onChange, onNext }: StepDetailsProps) {
  const { t } = useTranslation();
  const [nameMissing, setNameMissing] = useState(false);
  const check = useMutation({
    mutationFn: (address: string) => api.checkSiteUrl(address),
    // A site that answers and looks like WordPress needs no extra click.
    onSuccess: (result) => {
      if (concernKey(result) === null) onNext(result);
    },
  });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const missing = name.trim() === "";
    setNameMissing(missing);
    if (!missing) check.mutate(url);
  };
  const concern = check.data ? concernKey(check.data) : null;

  return (
    <form onSubmit={submit} className="flex flex-col gap-5">
      <h2 className="text-lg font-medium">{t("wizard.details.heading")}</h2>
      <Field
        label={t("wizard.details.name")}
        hint={t("wizard.details.nameHint")}
        value={name}
        aria-invalid={nameMissing}
        autoFocus
        onChange={(event) => onChange({ name: event.target.value, url })}
      />
      {nameMissing ? <ErrorNote error={{ code: "invalid_site_name", message: "" }} /> : null}
      <Field
        label={t("wizard.details.url")}
        hint={t("wizard.details.urlHint")}
        value={url}
        inputMode="url"
        onChange={(event) => {
          check.reset();
          onChange({ name, url: event.target.value });
        }}
      />

      {check.isPending ? (
        <p role="status" className="text-sm text-muted-foreground">
          {t("wizard.check.checking")}
        </p>
      ) : null}
      {check.error ? <ErrorNote error={check.error} /> : null}

      {check.data && concern === null ? (
        <p role="status" className="flex items-start gap-2 text-sm">
          <CircleCheck className="mt-0.5 size-4 shrink-0 text-emerald-600" aria-hidden="true" />
          {check.data.probe.title
            ? t("wizard.check.ok", { title: check.data.probe.title })
            : t("wizard.check.okNoTitle")}
        </p>
      ) : null}
      {check.data && concern !== null ? (
        <div
          role="alert"
          className="flex items-start gap-2 rounded-lg border border-amber-500/40 bg-amber-500/5 px-4 py-3 text-sm"
        >
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber-600" aria-hidden="true" />
          <p>{t(`wizard.check.${concern}`, { status: check.data.probe.status })}</p>
        </div>
      ) : null}

      <div className="flex justify-end gap-2">
        {check.data && concern !== null && concern !== "duplicate" ? (
          <Button type="button" variant="outline" onClick={() => check.data && onNext(check.data)}>
            {t("wizard.details.continueAnyway")}
          </Button>
        ) : null}
        <Button type="submit" disabled={check.isPending}>
          {check.data && concern !== null ? t("wizard.details.check") : t("common.next")}
        </Button>
      </div>
    </form>
  );
}
