import { useMutation } from "@tanstack/react-query";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Field } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { api, type Site } from "@/lib/api";

import { HOSTS, parsePort, USUAL_PORT, type HostId } from "./hosts";

interface StepServerProps {
  site: Site;
  host: HostId;
  onHostChange: (host: HostId) => void;
  onSaved: (site: Site) => void;
}

/** Step 1: which hosting, and the server, port and username to log in with. */
export function StepServer({ site, host, onHostChange, onSaved }: StepServerProps) {
  const { t } = useTranslation();
  const [server, setServer] = useState(site.sshHost ?? "");
  const [user, setUser] = useState(site.sshUser ?? "");
  const [port, setPort] = useState(String(site.sshHost ? site.sshPort : USUAL_PORT[host]));
  const save = useMutation({
    mutationFn: () => api.sshSaveServer(site.id, { host: server, port: parsePort(port) ?? 0, user }),
    onSuccess: onSaved,
  });

  const chooseHost = (next: HostId) => {
    // Follow the host's usual port unless the user already typed their own.
    if (port === String(USUAL_PORT[host])) setPort(String(USUAL_PORT[next]));
    onHostChange(next);
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    save.mutate();
  };

  return (
    <form onSubmit={submit} className="flex flex-col gap-5">
      <div>
        <h2 className="text-lg font-medium">{t("connect.server.heading")}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{t("connect.server.intro")}</p>
      </div>

      <div role="group" aria-label={t("connect.server.hostType")} className="flex flex-wrap gap-1.5">
        {HOSTS.map((option) => (
          <Button
            key={option}
            type="button"
            size="sm"
            variant={option === host ? "default" : "outline"}
            aria-pressed={option === host}
            onClick={() => chooseHost(option)}
          >
            {t(`connect.server.hosts.${option}`)}
          </Button>
        ))}
      </div>
      <p className="rounded-lg border bg-muted/40 px-4 py-3 text-sm">{t(`connect.server.where.${host}`)}</p>

      <div className="grid gap-4 sm:grid-cols-[1fr_8rem]">
        <Field
          label={t("connect.server.host")}
          hint={t("connect.server.hostHint")}
          value={server}
          onChange={(event) => setServer(event.target.value)}
        />
        <Field
          label={t("connect.server.port")}
          inputMode="numeric"
          maxLength={5}
          value={port}
          onChange={(event) => setPort(event.target.value.replace(/\D/g, ""))}
        />
      </div>
      <Field label={t("connect.server.user")} value={user} onChange={(event) => setUser(event.target.value)} />

      {save.error ? <ErrorNote error={save.error} /> : null}
      <div className="flex justify-end">
        <Button type="submit" disabled={save.isPending}>
          {t("connect.server.submit")}
        </Button>
      </div>
    </form>
  );
}
