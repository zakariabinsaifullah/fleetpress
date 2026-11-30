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
 * Step 3: review and save. Connecting (SSH keys, pairing code) is built in Phases 3 and 4,
 * so for now the site is saved as "Not connected yet" with any SSH details already known.
 */
export function StepFinish({ name, url, mode, onBack, onCreated }: StepFinishProps) {
  const { t } = useTranslation();
  const create = useCreateSite();
  const [tags, setTags] = useState("");
  const [sshHost, setSshHost] = useState("");
  const [sshUser, setSshUser] = useState("");
  const [sshPort, setSshPort] = useState("");
  const [wpPath, setWpPath] = useState("");

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const port = sshPort.trim() === "" ? null : Number(sshPort);
    create.mutate(
      {
        name,
        url,
        connectionMode: mode,
        tags: parseTags(tags),
        ...(mode === "ssh"
          ? { sshHost: sshHost || null, sshUser: sshUser || null, sshPort: port, wpPath: wpPath || null }
          : {}),
      },
      { onSuccess: onCreated },
    );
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
        <p>{t("wizard.finish.pendingNote")}</p>
      </div>

      {mode === "ssh" ? (
        <fieldset className="flex flex-col gap-4">
          <legend className="text-sm font-medium">{t("wizard.finish.sshHeading")}</legend>
          <p className="text-sm text-muted-foreground">{t("wizard.finish.sshIntro")}</p>
          <div className="grid gap-4 sm:grid-cols-2">
            <Field
              label={t("wizard.finish.sshHost")}
              hint={t("wizard.finish.sshHostHint")}
              optional
              value={sshHost}
              onChange={(event) => setSshHost(event.target.value)}
            />
            <Field
              label={t("wizard.finish.sshUser")}
              optional
              value={sshUser}
              onChange={(event) => setSshUser(event.target.value)}
            />
            <Field
              label={t("wizard.finish.sshPort")}
              hint={t("wizard.finish.sshPortHint")}
              optional
              inputMode="numeric"
              pattern="[0-9]*"
              maxLength={5}
              value={sshPort}
              onChange={(event) => setSshPort(event.target.value.replace(/\D/g, ""))}
            />
            <Field
              label={t("wizard.finish.wpPath")}
              hint={t("wizard.finish.wpPathHint")}
              optional
              value={wpPath}
              onChange={(event) => setWpPath(event.target.value)}
            />
          </div>
        </fieldset>
      ) : null}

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
          {t("wizard.finish.submit")}
        </Button>
      </div>
    </form>
  );
}
