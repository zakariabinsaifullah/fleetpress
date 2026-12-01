import { TriangleAlert } from "lucide-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link, useLocation, useNavigate } from "react-router";

import { ErrorNote } from "@/components/ErrorNote";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { selectClassName } from "@/components/ui/native-select";
import { useSettings } from "@/features/settings/useSettings";
import { HealthLabel, ModeBadge } from "@/features/sites/SiteBadges";
import type { RunOptions, Site } from "@/lib/api";
import { displayUrl } from "@/lib/format";

import { useStartRun } from "./queries";
import { RunPreviewLine } from "./RunPreviewLine";
import { canRun, effective, loadOptions, pick, saveOptions, tagsOf } from "./selection";

const CHECKBOX = "mt-0.5 size-4 shrink-0 accent-primary";

function Choice(props: {
  type: "radio" | "checkbox";
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  hint?: string;
}) {
  return (
    <label className="flex items-start gap-3 text-sm has-disabled:opacity-60">
      <input
        type={props.type}
        className={CHECKBOX}
        checked={props.checked}
        disabled={props.disabled}
        onChange={(event) => props.onChange(event.target.checked)}
      />
      <span>
        <span className="font-medium">{props.label}</span>
        {props.hint ? <span className="mt-0.5 block text-muted-foreground">{props.hint}</span> : null}
      </span>
    </label>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="rounded-xl border p-5">
      <h2 className="mb-4 text-sm font-medium">{title}</h2>
      {children}
    </section>
  );
}

/** Pick sites and what to do, then start. Not shown while another run is in progress. */
/**
 * What an "Install updates" button asks for when it opens this page: install mode, with
 * the given sites (or every site with updates) ticked. The user still presses Start.
 */
export interface InstallPreset {
  install: true;
  siteIds?: string[];
}

function presetOf(state: unknown): InstallPreset | null {
  if (typeof state !== "object" || state === null || !("install" in state) || state.install !== true) {
    return null;
  }
  const ids = "siteIds" in state && Array.isArray(state.siteIds) ? state.siteIds : undefined;
  return { install: true, siteIds: ids?.filter((id): id is string => typeof id === "string") };
}

export function RunSetup({ sites }: { sites: Site[] }) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const preset = presetOf(useLocation().state);
  const settings = useSettings();
  const start = useStartRun();
  const [selected, setSelected] = useState<ReadonlySet<string>>(() =>
    preset
      ? new Set(pick(sites, (site) => (preset.siteIds ? preset.siteIds.includes(site.id) : site.updatesCount > 0)))
      : new Set(),
  );
  const [options, setOptions] = useState<RunOptions>(() =>
    preset ? { ...loadOptions(), checkOnly: false } : loadOptions(),
  );
  const tags = tagsOf(sites);
  const coreOff = settings.data?.coreUpdatePolicy === "none";

  const set = (change: Partial<RunOptions>) => setOptions({ ...options, ...change });
  const toggle = (id: string, on: boolean) => {
    const next = new Set(selected);
    if (on) {
      next.add(id);
    } else {
      next.delete(id);
    }
    setSelected(next);
  };
  const begin = () => {
    const chosen = effective({ ...options, includeCore: options.includeCore && !coreOff });
    saveOptions(options);
    start.mutate(
      { siteIds: sites.filter((site) => selected.has(site.id)).map((site) => site.id), options: chosen },
      { onSuccess: (run) => void navigate(`/runs/${run.id}`) },
    );
  };

  return (
    <div className="flex flex-col gap-4">
      <Section title={t("runs.new.sites")}>
        <div className="mb-3 flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" onClick={() => setSelected(new Set(pick(sites)))}>
            {t("runs.new.selectAll")}
          </Button>
          <Button
            size="sm"
            variant="outline"
            onClick={() => setSelected(new Set(pick(sites, (site) => site.updatesCount > 0)))}
          >
            {t("runs.new.selectWithUpdates")}
          </Button>
          {tags.length > 0 ? (
            <select
              aria-label={t("runs.new.selectTag")}
              className={selectClassName("sm")}
              value=""
              onChange={(event) => {
                const tag = event.target.value;
                setSelected(new Set(pick(sites, (site) => site.tags.includes(tag))));
              }}
            >
              <option value="">{t("runs.new.selectTag")}</option>
              {tags.map((tag) => (
                <option key={tag} value={tag}>
                  {tag}
                </option>
              ))}
            </select>
          ) : null}
          <Button size="sm" variant="ghost" disabled={selected.size === 0} onClick={() => setSelected(new Set())}>
            {t("runs.new.selectNone")}
          </Button>
          <span className="ml-auto text-sm text-muted-foreground" role="status">
            {t("runs.new.selected", { count: selected.size })}
          </span>
        </div>
        <ul className="max-h-80 divide-y overflow-y-auto rounded-lg border">
          {sites.map((site) => (
            <li key={site.id}>
              <label className="flex items-center gap-3 px-3 py-2.5 text-sm has-disabled:opacity-60">
                <input
                  type="checkbox"
                  className="size-4 shrink-0 accent-primary"
                  checked={selected.has(site.id)}
                  disabled={!canRun(site)}
                  onChange={(event) => toggle(site.id, event.target.checked)}
                />
                <span className="min-w-0 flex-1">
                  <span className="block truncate font-medium">{site.name}</span>
                  <span className="block truncate text-xs text-muted-foreground">{displayUrl(site.url)}</span>
                </span>
                {canRun(site) ? (
                  <>
                    {site.updatesCount > 0 ? (
                      <Badge variant="secondary">{t("sites.updates", { count: site.updatesCount })}</Badge>
                    ) : null}
                    <HealthLabel site={site} />
                  </>
                ) : (
                  <span className="text-xs text-muted-foreground">{t("runs.new.notConnected")}</span>
                )}
                <ModeBadge mode={site.connectionMode} />
              </label>
            </li>
          ))}
        </ul>
        {sites.some((site) => !canRun(site)) && pick(sites).length === 0 ? (
          <p className="mt-3 text-sm text-muted-foreground">
            {t("runs.new.noSites")}{" "}
            <Link className="underline underline-offset-4" to="/sites">
              {t("sites.title")}
            </Link>
          </p>
        ) : null}
      </Section>

      <Section title={t("runs.new.what")}>
        <div role="radiogroup" aria-label={t("runs.new.what")} className="flex flex-col gap-3">
          <Choice
            type="radio"
            checked={options.checkOnly}
            onChange={() => set({ checkOnly: true })}
            label={t("runs.new.checkOnly")}
            hint={t("runs.new.checkOnlyHint")}
          />
          <Choice
            type="radio"
            checked={!options.checkOnly}
            onChange={() => set({ checkOnly: false })}
            label={t("runs.new.update")}
            hint={t("runs.new.updateHint")}
          />
        </div>
        {options.checkOnly ? null : (
          <div className="mt-4 flex flex-col gap-3 border-t pt-4 pl-7">
            {settings.data?.backupBeforeUpdates === false ? (
              <p className="flex items-start gap-2 rounded-lg bg-warning-muted px-3 py-2 text-sm text-warning-text">
                <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                <span>
                  {t("runs.new.noBackups")}{" "}
                  <Link className="underline underline-offset-4" to="/settings">
                    {t("settings.title")}
                  </Link>
                </span>
              </p>
            ) : null}
            <Choice
              type="checkbox"
              checked={options.includeCore && !coreOff}
              disabled={coreOff}
              onChange={(includeCore) => set({ includeCore })}
              label={t("runs.new.includeCore")}
              hint={coreOff ? t("runs.new.includeCoreOff") : t("runs.new.includeCoreHint")}
            />
            <Choice
              type="checkbox"
              checked={options.includeThemes}
              onChange={(includeThemes) => set({ includeThemes })}
              label={t("runs.new.includeThemes")}
            />
            <Choice
              type="checkbox"
              checked={options.includeTranslations}
              onChange={(includeTranslations) => set({ includeTranslations })}
              label={t("runs.new.includeTranslations")}
            />
            <Choice
              type="checkbox"
              checked={options.updateAnyway}
              onChange={(updateAnyway) => set({ updateAnyway })}
              label={t("runs.new.updateAnyway")}
              hint={t("runs.new.updateAnywayHint")}
            />
            {sites.some((site) => site.isTestSite && selected.has(site.id)) ? (
              <Choice
                type="checkbox"
                checked={options.testSitesFirst}
                onChange={(testSitesFirst) => set({ testSitesFirst })}
                label={t("runs.new.testSitesFirst")}
                hint={t("runs.new.testSitesFirstHint")}
              />
            ) : null}
          </div>
        )}
      </Section>

      {!options.checkOnly && selected.size > 0 ? (
        <RunPreviewLine
          sites={sites.filter((site) => selected.has(site.id))}
          options={effective({ ...options, includeCore: options.includeCore && !coreOff })}
          corePolicy={settings.data?.coreUpdatePolicy ?? "minor"}
          backups={settings.data?.backupBeforeUpdates ?? true}
        />
      ) : null}
      {start.error ? <ErrorNote error={start.error} /> : null}
      <div>
        <Button size="lg" disabled={selected.size === 0 || start.isPending} onClick={begin}>
          {start.isPending
            ? t("runs.new.starting")
            : options.checkOnly
              ? t("runs.new.startCheck")
              : t("runs.new.startUpdate")}
        </Button>
      </div>
    </div>
  );
}
