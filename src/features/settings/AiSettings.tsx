import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, KeyRound, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Mono } from "@/components/Mono";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { selectClassName } from "@/components/ui/native-select";
import { AI_MODELS, api, type AiProvider, type Settings } from "@/lib/api";

import { OptionGroup } from "./OptionGroup";
import { SettingRow } from "./SettingRow";
import { useUpdateSettings } from "./useSettings";

const PROVIDERS: readonly AiProvider[] = ["claudeCli", "anthropicApi"];

/** Settings → AI: which way FleetPress reaches Claude, and what that way needs. */
export function AiSettings({ settings }: { settings: Settings }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const update = useUpdateSettings();
  const [key, setKey] = useState("");
  const status = useQuery({ queryKey: ["ai-status"], queryFn: () => api.aiStatus(false) });
  const signIn = useMutation({ mutationFn: () => api.aiStatus(true) });
  const saveKey = useMutation({
    mutationFn: (value: string | null) => api.setAiApiKey(value),
    onSuccess: (saved) => {
      // The key is not kept in the form after saving.
      setKey("");
      queryClient.setQueryData(["settings"], saved);
      void queryClient.invalidateQueries({ queryKey: ["ai-status"] });
    },
  });
  const cli = signIn.data?.cli ?? status.data?.cli;

  return (
    <div className="rounded-xl border px-6">
      <OptionGroup
        label={t("settings.ai.provider.label")}
        description={t("settings.ai.provider.description")}
        options={PROVIDERS.map((value) => ({ value, label: t(`settings.ai.provider.${value}`) }))}
        value={settings.aiProvider}
        onChange={(aiProvider) => update.mutate({ aiProvider })}
      />
      {settings.aiProvider === "claudeCli" ? (
        <SettingRow label={t("settings.ai.cli.label")} description={t("settings.ai.cli.description")}>
          <div className="flex flex-col items-end gap-2 text-sm">
            {cli?.path ? (
              <span className="flex items-center gap-1.5 text-success-text">
                <CircleCheck className="size-4" aria-hidden="true" />
                {t("settings.ai.cli.found", { version: cli.version ?? "" })}
              </span>
            ) : status.isPending ? null : (
              <span className="flex items-center gap-1.5 text-warning-text">
                <TriangleAlert className="size-4" aria-hidden="true" />
                {t("settings.ai.cli.missing")}
              </span>
            )}
            {cli?.path ? (
              <Button size="sm" variant="outline" disabled={signIn.isPending} onClick={() => signIn.mutate()}>
                {signIn.isPending ? t("settings.ai.cli.checking") : t("settings.ai.cli.check")}
              </Button>
            ) : null}
            {cli?.signedIn === true ? <span className="text-success-text">{t("settings.ai.cli.signedIn")}</span> : null}
            {cli?.signedIn === false ? (
              <span className="text-warning-text">{t("settings.ai.cli.signedOut")}</span>
            ) : null}
            {status.data && !status.data.helperFound ? (
              <span className="text-warning-text">{t("settings.ai.cli.helperMissing")}</span>
            ) : null}
          </div>
        </SettingRow>
      ) : (
        <>
          <SettingRow label={t("settings.ai.key.label")} description={t("settings.ai.key.description")}>
            <form
              className="flex items-center gap-2"
              onSubmit={(event) => {
                event.preventDefault();
                if (key.trim() !== "" && !saveKey.isPending) {
                  saveKey.mutate(key.trim());
                }
              }}
            >
              {settings.hasAnthropicKey ? (
                <span className="flex items-center gap-1.5 text-sm text-success-text">
                  <KeyRound className="size-4" aria-hidden="true" />
                  {t("settings.ai.key.saved")}
                </span>
              ) : null}
              <Input
                type="password"
                autoComplete="off"
                spellCheck={false}
                aria-label={t("settings.ai.key.label")}
                placeholder={t("settings.ai.key.placeholder")}
                className="w-56 font-mono"
                value={key}
                onChange={(event) => setKey(event.target.value)}
              />
              <Button type="submit" variant="outline" disabled={key.trim() === "" || saveKey.isPending}>
                {t("settings.ai.key.save")}
              </Button>
              {settings.hasAnthropicKey ? (
                <Button
                  type="button"
                  variant="outline"
                  disabled={saveKey.isPending}
                  onClick={() => saveKey.mutate(null)}
                >
                  {t("settings.ai.key.remove")}
                </Button>
              ) : null}
            </form>
          </SettingRow>
          <SettingRow label={t("settings.ai.model.label")} description={t("settings.ai.model.description")}>
            <select
              aria-label={t("settings.ai.model.label")}
              className={selectClassName()}
              value={settings.aiModel}
              onChange={(event) => update.mutate({ aiModel: event.target.value })}
            >
              {AI_MODELS.map((model) => (
                <option key={model} value={model}>
                  {t(`settings.ai.model.${model}`)}
                </option>
              ))}
            </select>
          </SettingRow>
        </>
      )}
      <p className="pb-5 text-sm text-muted-foreground">
        {t("settings.ai.privacy")} <Mono>{settings.aiProvider === "claudeCli" ? "claude" : "api.anthropic.com"}</Mono>
      </p>
      {status.error ? <ErrorNote error={status.error} /> : null}
      {signIn.error ? <ErrorNote error={signIn.error} /> : null}
      {saveKey.error ? <ErrorNote error={saveKey.error} /> : null}
      {update.error ? <ErrorNote error={update.error} /> : null}
    </div>
  );
}
