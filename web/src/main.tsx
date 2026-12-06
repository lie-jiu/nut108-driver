/*
 * 字体全部本地打包，构建后没有任何外部字体请求。
 * 全站只有 400 / 500 两档字重：拉丁走 @fontsource 的 latin 切片，
 * 中文走 `styles/fonts.css` 里的子集字体 —— 完整版 Noto Sans SC 有 10.5 MB，
 * 子集只覆盖静态文案用到的 693 个字符（约 172 KB）。
 * fontsource 自带 font-display: swap，不会 FOIT。
 */
import "@fontsource/fira-sans/latin-400.css";
import "@fontsource/fira-sans/latin-500.css";
import "@fontsource/fira-code/latin-500.css";

import "./styles/fonts.css";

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
