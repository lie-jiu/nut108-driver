import { MantineProvider } from "@mantine/core";
import "@mantine/core/styles.css";
import { useEffect, useState } from "react";

import { ConfirmDialog } from "./components/ConfirmDialog";
import { PageBoundary } from "./components/PageBoundary";
import { NavRail, StatusBar, Titlebar, type Page } from "./components/Shell";
import { Toast } from "./components/Toast";
import { KeymapPage } from "./pages/KeymapPage";
import { LightingPage } from "./pages/LightingPage";
import { MacroPage } from "./pages/MacroPage";
import { ProfilesPage } from "./pages/ProfilesPage";
import { useApp } from "./store/app";
import "./styles.css";

export default function App() {
  const ready = useApp((state) => state.ready);
  const bootstrap = useApp((state) => state.bootstrap);
  const [page, setPage] = useState<Page>(() => {
    // `?page=lighting` 方便截图与排障
    const requested = new URLSearchParams(window.location.search).get("page");
    if (requested === "lighting" || requested === "macro" || requested === "profiles") {
      return requested;
    }
    return "keymap";
  });

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  return (
    <MantineProvider defaultColorScheme="dark">
      <div className="app-shell">
        <Titlebar page={page} />
        <div className="app-body">
          <NavRail page={page} onPage={setPage} />
          <main className="workspace">
            <PageBoundary key={page}>
              {!ready ? (
                <div className="boot">正在加载布局与配置…</div>
              ) : page === "keymap" ? (
                <KeymapPage />
              ) : page === "lighting" ? (
                <LightingPage />
              ) : page === "macro" ? (
                <MacroPage />
              ) : (
                <ProfilesPage />
              )}
            </PageBoundary>
          </main>
        </div>
        <StatusBar />
      </div>
      <ConfirmDialog />
      <Toast />
    </MantineProvider>
  );
}
