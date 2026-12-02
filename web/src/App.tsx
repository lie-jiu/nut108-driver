import { createTheme, MantineProvider } from "@mantine/core";
import "@mantine/core/styles.css";
import { useEffect, useState } from "react";

import { ConfirmDialog } from "./components/ConfirmDialog";
import { PageBoundary } from "./components/PageBoundary";
import { StatusBar, Titlebar, type Page } from "./components/Shell";
import { Toast } from "./components/Toast";
import { KeymapPage } from "./pages/KeymapPage";
import { LightingPage } from "./pages/LightingPage";
import { MacroPage } from "./pages/MacroPage";
import { ProfilesPage } from "./pages/ProfilesPage";
import { RhythmPage } from "./pages/RhythmPage";
import { useApp } from "./store/app";
import "./styles.css";

/** VIA 的暖色系：深棕底 + 浅灰菜单 + 蜜桃色 accent。 */
const theme = createTheme({
  fontFamily:
    '"Fira Sans", "Segoe UI Variable Display", "Segoe UI", "Microsoft YaHei", system-ui, sans-serif',
  primaryColor: "nut",
  colors: {
    nut: [
      "#fdf1ed",
      "#f9e0d8",
      "#f3c6b9",
      "#efb4a8",
      "#e99e8f",
      "#dd8878",
      "#c97263",
      "#a95b4d",
      "#7f4338",
      "#552c25",
    ],
  },
  defaultRadius: "sm",
  headings: { fontWeight: "400" },
});

export default function App() {
  const ready = useApp((state) => state.ready);
  const bootstrap = useApp((state) => state.bootstrap);
  const [page, setPage] = useState<Page>(() => {
    // `?page=lighting` 方便截图与排障
    const requested = new URLSearchParams(window.location.search).get("page");
    if (
      requested === "lighting" ||
      requested === "rhythm" ||
      requested === "macro" ||
      requested === "profiles"
    ) {
      return requested;
    }
    return "keymap";
  });

  useEffect(() => {
    void bootstrap();
  }, [bootstrap]);

  return (
    <MantineProvider defaultColorScheme="dark" theme={theme}>
      <div className="app-shell">
        <Titlebar />
        <main className="configure">
          <PageBoundary key={page}>
            {!ready ? (
              <div className="boot">正在加载布局与配置…</div>
            ) : page === "keymap" ? (
              <KeymapPage page={page} onPage={setPage} />
            ) : page === "lighting" ? (
              <LightingPage page={page} onPage={setPage} />
            ) : page === "rhythm" ? (
              <RhythmPage page={page} onPage={setPage} />
            ) : page === "macro" ? (
              <MacroPage page={page} onPage={setPage} />
            ) : (
              <ProfilesPage page={page} onPage={setPage} />
            )}
          </PageBoundary>
        </main>
        <StatusBar />
      </div>
      <ConfirmDialog />
      <Toast />
    </MantineProvider>
  );
}
