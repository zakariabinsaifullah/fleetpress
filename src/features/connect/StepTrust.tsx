import { useMutation, useQuery } from "@tanstack/react-query";
import { ShieldAlert, ShieldCheck } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { api, type Site } from "@/lib/api";

interface StepTrustProps {
  site: Site;
  onBack: () => void;
  onTrusted: () => void;
}

function Fingerprint({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="mt-0.5 font-mono text-sm break-all">{value}</dd>
    </div>
  );
}

/**
 * Step 2: trust on first use. A new server is shown with its fingerprint and the user
 * decides. A server whose identity changed is blocked, and is only accepted after a
 * separate confirmation.
 */
export function StepTrust({ site, onBack, onTrusted }: StepTrustProps) {
  const { t } = useTranslation();
  const [confirmingReplace, setConfirmingReplace] = useState(false);
  const scan = useQuery({
    queryKey: ["ssh-scan", site.id, site.sshHost, site.sshPort],
    queryFn: () => api.sshScanHost(site.id),
    gcTime: 0,
    staleTime: 0,
  });
  const trust = useMutation({
    mutationFn: (replaceChanged: boolean) => api.sshTrustHost(site.id, scan.data?.fingerprint ?? "", replaceChanged),
    onSuccess: onTrusted,
  });
  const found = scan.data;

  return (
    <div className="flex flex-col gap-5">
      <h2 className="text-lg font-medium">{t("connect.trust.heading")}</h2>
      {scan.isFetching ? <p className="text-sm text-muted-foreground">{t("connect.trust.checking")}</p> : null}
      {scan.error ? <ErrorNote error={scan.error} /> : null}

      {found && found.status !== "changed" ? (
        <div className="flex flex-col gap-4 rounded-xl border p-5">
          <p className="flex items-start gap-2 text-sm">
            <ShieldCheck className="mt-0.5 size-4 shrink-0 text-emerald-600" aria-hidden="true" />
            {found.status === "new" ? t("connect.trust.new") : t("connect.trust.trusted")}
          </p>
          <dl className="flex flex-col gap-3">
            <Fingerprint label={t("connect.trust.fingerprint")} value={found.fingerprint} />
            <Fingerprint label={t("connect.trust.keyType")} value={found.keyType} />
          </dl>
          {found.status === "new" ? (
            <p className="text-xs text-muted-foreground">{t("connect.trust.compare")}</p>
          ) : null}
        </div>
      ) : null}

      {found?.status === "changed" ? (
        <div role="alert" className="flex flex-col gap-4 rounded-xl border border-destructive/50 bg-destructive/5 p-5">
          <p className="flex items-start gap-2 font-medium text-destructive">
            <ShieldAlert className="mt-0.5 size-5 shrink-0" aria-hidden="true" />
            {t("connect.trust.changedTitle")}
          </p>
          <p className="text-sm">{t("connect.trust.changedBody")}</p>
          <dl className="flex flex-col gap-3">
            <Fingerprint label={t("connect.trust.trustedBefore")} value={found.trustedFingerprint ?? ""} />
            <Fingerprint label={t("connect.trust.shownNow")} value={found.fingerprint} />
          </dl>
        </div>
      ) : null}

      {trust.error && !confirmingReplace ? <ErrorNote error={trust.error} /> : null}

      <div className="flex justify-between gap-2">
        <Button type="button" variant="outline" onClick={onBack}>
          {t("common.back")}
        </Button>
        {found?.status === "new" ? (
          <Button type="button" disabled={trust.isPending} onClick={() => trust.mutate(false)}>
            {t("connect.trust.trustButton")}
          </Button>
        ) : null}
        {found?.status === "trusted" ? (
          <Button type="button" onClick={onTrusted}>
            {t("common.next")}
          </Button>
        ) : null}
        {found?.status === "changed" ? (
          <Button
            type="button"
            variant="outline"
            onClick={() => {
              trust.reset();
              setConfirmingReplace(true);
            }}
          >
            {t("connect.trust.replace")}
          </Button>
        ) : null}
      </div>

      <ConfirmDialog
        open={confirmingReplace}
        onOpenChange={setConfirmingReplace}
        title={t("connect.trust.replaceTitle")}
        message={t("connect.trust.replaceMessage")}
        confirmLabel={t("connect.trust.replaceConfirm")}
        destructive
        busy={trust.isPending}
        error={trust.error}
        onConfirm={() => trust.mutate(true, { onSuccess: () => setConfirmingReplace(false) })}
      />
    </div>
  );
}
