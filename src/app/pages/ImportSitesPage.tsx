import { ArrowLeft, FileUp } from "lucide-react";
import { useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { PageHeader } from "@/components/PageHeader";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { useImportSites } from "@/features/sites/queries";

const EXAMPLE = `name,url,mode,ssh_host,ssh_user,ssh_port,wp_path
My Shop,https://shop.example,ssh,ssh.shop.example,shopuser,22,~/public_html
Client Blog,https://blog.example,plugin,,,,`;

/** Optional: add many sites at once from CSV text. */
export function ImportSitesPage() {
  const { t } = useTranslation();
  const importSites = useImportSites();
  const fileInput = useRef<HTMLInputElement>(null);
  const [csv, setCsv] = useState("");

  const readFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (file) {
      importSites.reset();
      setCsv(await file.text());
    }
    event.target.value = "";
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    // Enter in the form submits too: never import the same list twice at once.
    if (importSites.isPending || csv.trim() === "") {
      return;
    }
    importSites.mutate(csv);
  };
  const report = importSites.data;

  return (
    <div className="mx-auto max-w-3xl">
      <Link
        to="/sites"
        className="mb-4 inline-flex items-center gap-1.5 rounded-sm text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-3 focus-visible:ring-ring/50"
      >
        <ArrowLeft className="size-4" aria-hidden="true" />
        {t("siteDetail.back")}
      </Link>
      <div className="flex items-start gap-3">
        <PageHeader title={t("importSites.title")} description={t("importSites.intro")} />
        <Badge variant="secondary" className="mt-1.5">
          {t("common.optional")}
        </Badge>
      </div>

      <form onSubmit={submit} className="flex flex-col gap-5">
        <div className="rounded-xl border bg-muted/30 p-5 text-sm">
          <p>{t("importSites.columns")}</p>
          <p className="mt-3 font-medium">{t("importSites.example")}</p>
          <pre className="mt-1 overflow-x-auto font-mono text-xs leading-relaxed text-muted-foreground">{EXAMPLE}</pre>
        </div>

        <div>
          <input
            ref={fileInput}
            type="file"
            accept=".csv,text/csv,text/plain"
            className="sr-only"
            tabIndex={-1}
            onChange={readFile}
          />
          <Button type="button" variant="outline" onClick={() => fileInput.current?.click()}>
            <FileUp aria-hidden="true" />
            {t("importSites.chooseFile")}
          </Button>
        </div>

        <div className="flex flex-col gap-1.5">
          <Label htmlFor="import-csv">{t("importSites.paste")}</Label>
          <Textarea
            id="import-csv"
            rows={8}
            className="font-mono text-xs"
            spellCheck={false}
            value={csv}
            onChange={(event) => {
              importSites.reset();
              setCsv(event.target.value);
            }}
          />
        </div>

        {importSites.error ? <ErrorNote error={importSites.error} /> : null}

        {report ? (
          <div role="status" className="flex flex-col gap-3 rounded-xl border p-5 text-sm">
            <p className="font-medium">
              {report.imported > 0
                ? t("importSites.imported", { count: report.imported })
                : t("importSites.importedNone")}
            </p>
            {report.errors.length > 0 ? (
              <div>
                <p className="mb-2 text-muted-foreground">{t("importSites.errorsTitle")}</p>
                <ul className="flex flex-col gap-1.5">
                  {report.errors.map((problem) => (
                    <li key={problem.line} className="flex gap-3">
                      <span className="w-20 shrink-0 font-medium tabular-nums">
                        {t("importSites.line", { line: problem.line })}
                      </span>
                      <span>{t(`errors.${problem.code}.message`, { defaultValue: problem.message })}</span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </div>
        ) : null}

        <div className="flex justify-end gap-2">
          {report && report.imported > 0 ? (
            <Button variant="outline" asChild>
              <Link to="/sites">{t("importSites.done")}</Link>
            </Button>
          ) : null}
          <Button type="submit" disabled={csv.trim() === "" || importSites.isPending}>
            {t("importSites.submit")}
          </Button>
        </div>
      </form>
    </div>
  );
}
