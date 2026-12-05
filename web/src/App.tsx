import { useEffect, useMemo } from "react";

import { AppShell } from "./layout/AppShell";
import { themeOf } from "./lib/theme";
import { useWorkspace } from "./store/workspace";
import "./styles/app.css";

/**
 * 应用入口：只负责把主题写到 `<html data-theme>`（CSS 变量由它驱动），
 * 其余全部交给 AppShell。主题 token 的单一数据源是 `lib/theme.ts`。
 */
export default function App() {
  const themeId = useWorkspace((state) => state.themeId);
  const activeTheme = useMemo(() => themeOf(themeId), [themeId]);

  useEffect(() => {
    document.documentElement.dataset.theme = activeTheme.id;
  }, [activeTheme]);

  return <AppShell />;
}
