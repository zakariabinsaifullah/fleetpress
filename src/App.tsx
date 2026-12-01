import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { HashRouter, Navigate, Route, Routes } from "react-router";

import { AppShell } from "@/app/AppShell";
import { AddSitePage } from "@/app/pages/AddSitePage";
import { ConnectSitePage } from "@/app/pages/ConnectSitePage";
import { DashboardPage } from "@/app/pages/DashboardPage";
import { HelpPage } from "@/app/pages/HelpPage";
import { ImportSitesPage } from "@/app/pages/ImportSitesPage";
import { RunDetailPage } from "@/app/pages/RunDetailPage";
import { ReportsPage } from "@/app/pages/ReportsPage";
import { PluginsPage } from "@/app/pages/PluginsPage";
import { RunsPage } from "@/app/pages/RunsPage";
import { SettingsPage } from "@/app/pages/SettingsPage";
import { SiteDetailPage } from "@/app/pages/SiteDetailPage";
import { SitesPage } from "@/app/pages/SitesPage";
import { WelcomePage } from "@/app/pages/WelcomePage";
import { ThemeProvider } from "@/components/ThemeProvider";
import { CloseGuard } from "@/features/runs/CloseGuard";
import { RunEventsSync } from "@/features/runs/RunEventsSync";
import { SettingsSync } from "@/features/settings/SettingsSync";

const queryClient = new QueryClient({
  // Data comes from the local backend, not a network API.
  defaultOptions: { queries: { retry: false, refetchOnWindowFocus: false } },
});

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <ThemeProvider>
        <SettingsSync />
        <RunEventsSync />
        <CloseGuard />
        <HashRouter>
          <Routes>
            <Route element={<AppShell />}>
              <Route index element={<DashboardPage />} />
              <Route path="sites" element={<SitesPage />} />
              <Route path="sites/new" element={<AddSitePage />} />
              <Route path="sites/import" element={<ImportSitesPage />} />
              <Route path="sites/:id" element={<SiteDetailPage />} />
              <Route path="sites/:id/connect" element={<ConnectSitePage />} />
              <Route path="plugins" element={<PluginsPage />} />
              <Route path="runs" element={<RunsPage />} />
              <Route path="reports" element={<ReportsPage />} />
              <Route path="runs/:id" element={<RunDetailPage />} />
              <Route path="settings" element={<SettingsPage />} />
              <Route path="help" element={<HelpPage />} />
              <Route path="welcome" element={<WelcomePage />} />
              <Route path="*" element={<Navigate to="/" replace />} />
            </Route>
          </Routes>
        </HashRouter>
      </ThemeProvider>
    </QueryClientProvider>
  );
}
