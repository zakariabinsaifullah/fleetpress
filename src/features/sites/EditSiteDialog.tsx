import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Field } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import type { Site } from "@/lib/api";

import { parseTags } from "./filter";
import { toUpdate, useUpdateSite } from "./queries";

interface EditSiteDialogProps {
  site: Site;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function EditSiteDialog({ site, open, onOpenChange }: EditSiteDialogProps) {
  const { t } = useTranslation();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent showCloseButton={false} aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{t("siteDetail.editForm.title")}</DialogTitle>
        </DialogHeader>
        {/* Mounted only while open, so the form always starts from the saved values. */}
        {open ? <EditSiteForm site={site} onDone={() => onOpenChange(false)} /> : null}
      </DialogContent>
    </Dialog>
  );
}

function EditSiteForm({ site, onDone }: { site: Site; onDone: () => void }) {
  const { t } = useTranslation();
  const update = useUpdateSite(site.id);
  const [name, setName] = useState(site.name);
  const [url, setUrl] = useState(site.url);
  const [tags, setTags] = useState(site.tags.join(", "));

  const submit = (event: FormEvent) => {
    event.preventDefault();
    update.mutate({ ...toUpdate(site), name, url, tags: parseTags(tags) }, { onSuccess: onDone });
  };

  return (
    <form onSubmit={submit} className="flex flex-col gap-4">
      <Field label={t("siteDetail.editForm.name")} value={name} onChange={(event) => setName(event.target.value)} />
      <Field label={t("siteDetail.editForm.url")} value={url} onChange={(event) => setUrl(event.target.value)} />
      <Field
        label={t("siteDetail.editForm.tags")}
        hint={t("siteDetail.editForm.tagsHint")}
        optional
        value={tags}
        onChange={(event) => setTags(event.target.value)}
      />
      {update.error ? <ErrorNote error={update.error} /> : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onDone}>
          {t("common.cancel")}
        </Button>
        <Button type="submit" disabled={update.isPending}>
          {t("siteDetail.editForm.save")}
        </Button>
      </DialogFooter>
    </form>
  );
}
