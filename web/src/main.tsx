/*
 * 字体全部本地打包（@fontsource），构建后没有任何外部字体请求。
 * 只引常用字重；fontsource 自带 font-display: swap，不会 FOIT。
 */
import "@fontsource/fira-sans/400.css";
import "@fontsource/fira-sans/500.css";
import "@fontsource/fira-sans/600.css";
import "@fontsource/fira-code/500.css";
import "@fontsource/fira-code/600.css";
import "@fontsource/noto-sans-sc/400.css";
import "@fontsource/noto-sans-sc/500.css";

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import App from "./App";
import { readStoredTheme } from "./store/workspace";

// 在 React 挂载前写 data-theme：否则首屏会先按默认主题画一帧再切换。
document.documentElement.dataset.theme = readStoredTheme();

const container = document.getElementById("root");
if (!container) {
  throw new Error("找不到 #root 容器");
}

createRoot(container).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
