import { useMutation, useQuery } from "@tanstack/react-query";
import { Check, Copy } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Field } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { api, type ServerInfo, type Site } from "@/lib/api";
import { copyText } from "@/lib/clipboard";

import { GUIDE_STEPS, type HostId } from "./hosts";
import { OwnKey } from "./OwnKey";

interface StepKeyProps {
  site: Site;
  host: HostId;
  onBack: () => void;
  /** Called once FleetPress has logged in with the key. */
  onLoggedIn: (info: ServerInfo) => void;
}

type Method = "panel" | "password";

/** Step 3: get FleetPress's public key onto the hosting account, one of two ways. */
export function StepKey({ site, host, onBack, onLoggedIn }: StepKeyProps) {
  const { t } = useTranslation();
  const [method, setMethod] = useState<Method>("panel");
  const [password, setPassword] = useState("");
  const [copied, setCopied] = useState(false);
  const [usingOwnKey, setUsingOwnKey] = useState(false);
  const key = useQuery({ queryKey: ["ssh-public-key", site.id], queryFn: () => api.sshPublicKey(site.id) });

  // (a) The user added the key in their hosting panel: just try to log in.
  const check = useMutation({ mutationFn: () => api.sshCheckServer(site.id), onSuccess: onLoggedIn });
  // (b) Log in once with the password to add the key, then log in with the key.
  const install = useMutation({
    mutationFn: async (secret: string) => {
      await api.sshInstallKey(site.id, secret);
      return api.sshCheckServer(site.id);
    },
    // Whatever happens, the password does not stay in the form.
    onSettled: () => setPassword(""),
    onSuccess: onLoggedIn,
  });
  const busy = check.isPending || install.isPending;

  const copy = async () => {
    if (key.data && (await copyText(key.data.publicKey))) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    }
  };
  const choose = (next: Method) => {
    check.reset();
    install.reset();
    setMethod(next);
  };
  const submitPassword = (event: FormEvent) => {
    event.preventDefault();
    install.mutate(password);
  };

  return (
    <div className="flex flex-col gap-5">
      <div>
        <h2 className="text-lg font-medium">{t("connect.key.heading")}</h2>
        <p className="mt-1 text-sm text-muted-foreground">{t("connect.key.intro")}</p>
      </div>

      {key.error ? <ErrorNote error={key.error} /> : null}
      {key.data ? (
        <div className="rounded-xl border p-4">
          <div className="mb-2 flex items-center justify-between gap-3">
            <span className="text-sm font-medium">{t("connect.key.publicKey")}</span>
            <Button type="button" size="sm" variant="outline" onClick={() => void copy()}>
              {copied ? <Check aria-hidden="true" /> : <Copy aria-hidden="true" />}
              <span role="status">{copied ? t("connect.key.copied") : t("connect.key.copy")}</span>
            </Button>
          </div>
          <code className="block rounded-md bg-muted px-3 py-2 font-mono text-xs break-all select-all">
            {key.data.publicKey}
          </code>
        </div>
      ) : null}

      <div>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          aria-expanded={usingOwnKey}
          onClick={() => setUsingOwnKey(!usingOwnKey)}
        >
          {usingOwnKey ? t("connect.key.own.hide") : t("connect.key.own.toggle")}
        </Button>
        {usingOwnKey ? (
          <div className="mt-3">
            <OwnKey site={site} />
          </div>
        ) : null}
      </div>

      <div role="group" className="flex flex-wrap gap-1.5">
        {(["panel", "password"] as const).map((option) => (
          <Button
            key={option}
            type="button"
            variant={method === option ? "default" : "outline"}
            aria-pressed={method === option}
            onClick={() => choose(option)}
          >
            {t(option === "panel" ? "connect.key.optionPanel" : "connect.key.optionPassword")}
          </Button>
        ))}
      </div>

      {method === "panel" ? (
        <div className="flex flex-col gap-3 rounded-xl border bg-muted/30 p-5 text-sm">
          <p>{t("connect.key.panelIntro")}</p>
          <ol className="flex list-decimal flex-col gap-1.5 pl-5">
            {GUIDE_STEPS.map((step) => (
              <li key={step}>{t(`connect.key.guide.${host}.${step}`)}</li>
            ))}
          </ol>
          <p className="text-xs text-muted-foreground">{t("connect.key.namesDiffer")}</p>
        </div>
      ) : (
        <form
          id="ssh-password-form"
          onSubmit={submitPassword}
          className="flex flex-col gap-3 rounded-xl border bg-muted/30 p-5"
        >
          <p className="text-sm">{t("connect.key.passwordIntro")}</p>
          <Field
            label={t("connect.key.password")}
            type="password"
            autoComplete="off"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
        </form>
      )}

      {busy ? (
        <p role="status" className="text-sm text-muted-foreground">
          {t("connect.key.working")}
        </p>
      ) : null}
      {check.error ? <ErrorNote error={check.error} /> : null}
      {install.error ? <ErrorNote error={install.error} /> : null}

      <div className="flex justify-between gap-2">
        <Button type="button" variant="outline" onClick={onBack}>
          {t("common.back")}
        </Button>
        {method === "panel" ? (
          <Button type="button" disabled={busy} onClick={() => check.mutate()}>
            {t("connect.key.check")}
          </Button>
        ) : (
          <Button type="submit" form="ssh-password-form" disabled={busy || password === ""}>
            {t("connect.key.install")}
          </Button>
        )}
      </div>
    </div>
  );
}
