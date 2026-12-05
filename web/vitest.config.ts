import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    // 默认 node；需要 DOM 的用例在文件头用 `@vitest-environment jsdom` 单独声明
    environment: "node",
    include: ["src/**/*.test.ts", "src/**/*.test.tsx"],
  },
});
