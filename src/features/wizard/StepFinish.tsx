import { Info } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Field } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { parseTags } from "@/features/sites/filter";
import { useCreateSite } from "@/features/sites/queries";
import { ModeBadge } from "@/features/sites/SiteBadges";
import type { ConnectionMode, Site } from "@/lib/api";

interface StepFinishProps {
  name: string;
  url: string;
  mode: ConnectionMode;
  onBack: () => void;
  onCreated: (site: Site) => void;
}

/**
 * Step 3: review and save. An SSH site then goes straight on to the connect steps.
 * The plugin connection is built in Phase 4, so a plugin site is saved as "Not connected yet".
 */
export function StepFinish({ name, url, mode, onBack, onCreated }: StepFinishProps) {
  const { t } = useTranslation();
  const create = useCreateSite();
  const [tags, setTags] = useState("");

  const submit = (event: FormEvent) => {
    event.preventDefault();
    create.mutate({ name, url, connectionMode: mode, tags: parseTags(tags) }, { onSuccess: onCreated });
  };

  return (
    <form onSubmit={submit} className="flex flex-col gap-5">
      <h2 className="text-lg font-medium">{t("wizard.finish.heading", { name })}</h2>

      <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 rounded-xl border p-5 text-sm">
        <dt className="text-muted-foreground">{t("wizard.details.url")}</dt>
        <dd className="break-all">{url}</dd>
        <dt className="text-muted-foreground">{t("wizard.finish.connection")}</dt>
        <dd>
          <ModeBadge mode={mode} />
        </dd>
      </dl>

      <div className="flex gap-3 rounded-lg border bg-muted/40 px-4 py-3 text-sm">
        <Info className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        <p>{mode === "ssh" ? t("wizard.finish.pendingNoteSsh") : t("wizard.finish.pendingNote")}</p>
      </div>

      <Field
        label={t("wizard.finish.tags")}
        hint={t("wizard.finish.tagsHint")}
        optional
        value={tags}
        onChange={(event) => setTags(event.target.value)}
      />

      {create.error ? <ErrorNote error={create.error} /> : null}

      <div className="flex justify-between gap-2">
        <Button type="button" variant="outline" onClick={onBack}>
          {t("common.back")}
        </Button>
        <Button type="submit" disabled={create.isPending}>
          {mode === "ssh" ? t("wizard.finish.submitSsh") : t("wizard.finish.submit")}
        </Button>
      </div>
    </form>
  );
}
