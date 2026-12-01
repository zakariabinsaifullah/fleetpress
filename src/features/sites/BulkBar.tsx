import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Download, Search, Tag, Trash2, X } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";

import { ConfirmDialog } from "@/components/ConfirmDialog";
import { ErrorNote } from "@/components/ErrorNote";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { InstallPreset } from "@/features/runs/RunSetup";
import { useStartRun } from "@/features/runs/queries";
import { FIRST_OPTIONS, canRun } from "@/features/runs/selection";
import { api, type Site } from "@/lib/api";

import { splitBusy, withTag } from "./bulk";

/** What to do with the sites ticked in the table: check, update, tag or delete them. */
export function BulkBar({ sites, onClear }: { sites: Site[]; onClear: () => void }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const queryClient = useQueryClient();
  const start = useStartRun();
  const [tag, setTag] = useState("");
  const [confirming, setConfirming] = useState(false);
  const reload = () => void queryClient.invalidateQueries({ queryKey: ["sites"] });
  const runnable = sites.filter(canRun).map((site) => site.id);
  const { free, busy } = splitBusy(sites);

  const addTag = useMutation({
    mutationFn: async (value: string) => {
      // One at a time, so one bad site does not hide what happened to the others.
      for (const site of sites) {
        const update = withTag(site, value);
        if (update) {
          await api.updateSite(site.id, update);
        }
      }
    },
    onSettled: reload,
    onSuccess: () => setTag(""),
  });
  const remove = useMutation({
    mutationFn: async () => {
      for (const site of free) {
        await api.deleteSite(site.id);
      }
    },
    onSettled: reload,
    onSuccess: () => {
      setConfirming(false);
      onClear();
    },
  });
  const submitTag = (event: FormEvent) => {
    event.preventDefault();
    if (tag.trim() !== "" && !addTag.isPending) {
      addTag.mutate(tag.trim());
    }
  };

  return (
    <div className="mb-3 flex flex-col gap-2 rounded-xl border bg-muted/40 p-3">
      <div role="toolbar" aria-label={t("sites.bulk.label")} className="flex flex-wrap items-center gap-2 text-sm">
        <span className="font-medium">{t("sites.bulk.selected", { count: sites.length })}</span>
        <Button
          size="sm"
          variant="outline"
          disabled={runnable.length === 0 || start.isPending}
          onClick={() =>
            start.mutate(
              { siteIds: runnable, options: FIRST_OPTIONS },
              { onSuccess: (run) => void navigate(`/runs/${run.id}`) },
            )
          }
        >
          <Search aria-hidden="true" />
          {t("sites.bulk.check")}
        </Button>
        <Button
          size="sm"
          variant="outline"
          disabled={runnable.length === 0}
          onClick={() =>
            void navigate("/runs", { state: { install: true, siteIds: runnable } satisfies InstallPreset })
          }
        >
          <Download aria-hidden="true" />
          {t("sites.bulk.update")}
        </Button>
        <form onSubmit={submitTag} className="flex items-center gap-1">
          <Input
            aria-label={t("sites.bulk.tagLabel")}
            placeholder={t("sites.bulk.tagPlaceholder")}
            maxLength={30}
            className="h-8 w-36"
            value={tag}
            onChange={(event) => setTag(event.target.value)}
          />
          <Button size="sm" variant="outline" type="submit" disabled={tag.trim() === "" || addTag.isPending}>
            <Tag aria-hidden="true" />
            {t("sites.bulk.tag")}
          </Button>
        </form>
        <Button
          size="sm"
          variant="outline"
          className="text-destructive"
          disabled={free.length === 0}
          onClick={() => setConfirming(true)}
        >
          <Trash2 aria-hidden="true" />
          {t("sites.bulk.delete")}
        </Button>
        <Button size="sm" variant="ghost" className="ml-auto" onClick={onClear}>
          <X aria-hidden="true" />
          {t("sites.bulk.clear")}
        </Button>
      </div>
      {start.error ? <ErrorNote error={start.error} /> : null}
      {addTag.error ? <ErrorNote error={addTag.error} /> : null}
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={t("sites.bulk.deleteTitle", { count: free.length })}
        message={
          <>
            {t("sites.bulk.deleteMessage", { names: free.map((site) => site.name).join(", ") })}
            {busy.length > 0 ? ` ${t("sites.bulk.deleteBusy", { count: busy.length })}` : null}
          </>
        }
        confirmLabel={t("sites.bulk.deleteConfirm", { count: free.length })}
        destructive
        busy={remove.isPending}
        error={remove.error}
        onConfirm={() => remove.mutate()}
      />
    </div>
  );
}
