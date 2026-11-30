import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Field } from "@/components/Field";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { api, type ConnectionReport, type ServerInfo, type Site } from "@/lib/api";
import { cn } from "@/lib/utils";

interface StepWordpressProps {
  site: Site;
  info: ServerInfo;
  onInfo: (info: ServerInfo) => void;
  onBack: () => void;
  onConnected: (report: ConnectionReport, site: Site) => void;
}

/** Step 4: make sure WP-CLI is there, find the WordPress folder, and test the connection. */
export function StepWordpress({ site, info, onInfo, onBack, onConnected }: StepWordpressProps) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const [picked, setPicked] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const wpCliVersion = info.systemWpCli ?? info.installedWpCli;
  const ready = info.phpVersion !== null && wpCliVersion !== null;

  const installWpCli = useMutation({ mutationFn: () => api.sshInstallWpCli(site.id), onSuccess: onInfo });
  const candidates = useQuery({
    queryKey: ["ssh-wordpress", site.id, wpCliVersion],
    queryFn: () => api.sshFindWordpress(site.id),
    enabled: ready,
    gcTime: 0,
    staleTime: Infinity,
  });
  const connect = useMutation({
    mutationFn: async (path: string) => {
      await api.sshChooseWordpress(site.id, path);
      const report = await api.testSiteConnection(site.id);
      // The updates list is a bonus: a failure there must not undo a working connection.
      const connected = await api.refreshSiteInventory(site.id).catch(() => api.getSite(site.id));
      return { report, connected };
    },
    onSuccess: ({ report, connected }) => {
      queryClient.setQueryData(["sites", connected.id], connected);
      void queryClient.invalidateQueries({ queryKey: ["sites"], exact: true });
      onConnected(report, connected);
    },
  });

  const found = candidates.data ?? [];
  // The install that matches this site's address is chosen for the user.
  const chosen = typed.trim() || picked || found.find((candidate) => candidate.matches)?.path || "";
  const status = (version: string | null) =>
    version ? t("connect.wordpress.found", { version }) : t("connect.wordpress.notFound");

  return (
    <div className="flex flex-col gap-5">
      <h2 className="text-lg font-medium">{t("connect.wordpress.heading")}</h2>

      <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 rounded-xl border p-5 text-sm">
        <dt className="text-muted-foreground">{t("connect.wordpress.php")}</dt>
        <dd>{status(info.phpVersion)}</dd>
        <dt className="text-muted-foreground" title={t("connect.wordpress.wpCliExplain")}>
          {t("connect.wordpress.wpCli")}
        </dt>
        <dd>{status(wpCliVersion)}</dd>
      </dl>

      {info.isRoot ? (
        <p className="flex items-start gap-2 text-sm text-amber-700 dark:text-amber-400">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          {t("connect.wordpress.rootWarning")}
        </p>
      ) : null}
      {info.phpVersion === null ? <ErrorNote error={{ code: "php_missing", message: "" }} /> : null}

      {info.phpVersion !== null && wpCliVersion === null ? (
        <div className="flex flex-col gap-3 rounded-xl border bg-muted/30 p-5 text-sm">
          <p>{t("connect.wordpress.wpCliExplain")}</p>
          <p className="text-muted-foreground">{t("connect.wordpress.installNote")}</p>
          <div>
            <Button type="button" disabled={installWpCli.isPending} onClick={() => installWpCli.mutate()}>
              {installWpCli.isPending ? t("connect.wordpress.installing") : t("connect.wordpress.installWpCli")}
            </Button>
          </div>
          {installWpCli.error ? <ErrorNote error={installWpCli.error} /> : null}
        </div>
      ) : null}

      {ready ? (
        <>
          {candidates.isPending ? (
            <p className="text-sm text-muted-foreground">{t("connect.wordpress.searching")}</p>
          ) : null}
          {candidates.error ? <ErrorNote error={candidates.error} /> : null}
          {candidates.data && found.length === 0 ? <p className="text-sm">{t("connect.wordpress.noneFound")}</p> : null}

          {found.length > 0 ? (
            <fieldset className="flex flex-col gap-2">
              <legend className="mb-2 text-sm font-medium">{t("connect.wordpress.choose")}</legend>
              {found.map((candidate) => {
                const selected = typed.trim() === "" && chosen === candidate.path;
                return (
                  <label
                    key={candidate.path}
                    className={cn(
                      "flex cursor-pointer items-center gap-3 rounded-lg border px-4 py-3 text-sm",
                      selected && "border-primary ring-2 ring-primary/20",
                    )}
                  >
                    <input
                      type="radio"
                      name="wordpress-folder"
                      className="accent-primary"
                      checked={selected}
                      onChange={() => {
                        setTyped("");
                        setPicked(candidate.path);
                      }}
                    />
                    <span className="min-w-0 flex-1">
                      <span className="block font-mono break-all">{candidate.path}</span>
                      {candidate.matches ? null : (
                        <span className="block text-xs text-muted-foreground">
                          {candidate.siteUrl
                            ? t("connect.wordpress.otherSite", { url: candidate.siteUrl })
                            : t("connect.wordpress.unknownSite")}
                        </span>
                      )}
                    </span>
                    {candidate.matches ? <Badge>{t("connect.wordpress.matches")}</Badge> : null}
                  </label>
                );
              })}
            </fieldset>
          ) : null}

          {candidates.data ? (
            <Field
              label={t("connect.wordpress.manual")}
              hint={t("connect.wordpress.manualHint")}
              optional={found.length > 0}
              value={typed}
              onChange={(event) => setTyped(event.target.value)}
            />
          ) : null}
        </>
      ) : null}

      {connect.isPending ? (
        <p role="status" className="text-sm text-muted-foreground">
          {t("connect.wordpress.testing")}
        </p>
      ) : null}
      {connect.error ? <ErrorNote error={connect.error} /> : null}

      <div className="flex justify-between gap-2">
        <Button type="button" variant="outline" onClick={onBack}>
          {t("common.back")}
        </Button>
        <Button
          type="button"
          disabled={!ready || chosen === "" || connect.isPending}
          onClick={() => connect.mutate(chosen)}
        >
          {t("connect.wordpress.useFolder")}
        </Button>
      </div>
    </div>
  );
}
