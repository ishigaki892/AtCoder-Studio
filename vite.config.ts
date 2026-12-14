import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

const EMPTY = "\0empty";
const withoutKatex: Plugin = {
  name: "without-katex",
  enforce: "pre",
  resolveId: (source) => (source.startsWith("katex") ? EMPTY : undefined),
  load: (id) => (id === EMPTY ? "export default undefined;" : undefined),
};

// https://vite.dev/config/
export default defineConfig(({ mode }) => ({
  // ローカル版（mode が offline。src/edition.ts、D-280）では問題文の欄を使わない。数式の KaTeX は、読み込むだけで
  // 残る決まりになっているので、空の中身に差し替えて入れない
  plugins: [react(), mode === "offline" && withoutKatex],

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // 3. tell Vite to ignore watching `src-tauri`
      ignored: ["**/src-tauri/**"],
    },
  },
}));
