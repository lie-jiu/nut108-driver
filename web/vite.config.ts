import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri 会把 dist 目录打进安装包；这里只需要一个静态产物。
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    // 双栈监听：Windows 下 Node 默认只绑 ::1，127.0.0.1 会连不上导致 WebView2/浏览器白屏
    host: "::",
    port: 1420,
    strictPort: true,
    // 直接引用仓库根的 fixtures，避免复制一份布局数据造成漂移
    fs: { allow: [".."] },
  },
  build: {
    target: "chrome110",
    sourcemap: false,
    rollupOptions: {
      output: {
        // three 体积大且稳定，单独成块便于浏览器缓存，避免和 3D 业务代码一起失效。
        manualChunks(id) {
          if (id.includes("node_modules/three")) {
            return "three";
          }
        },
      },
    },
  },
});
