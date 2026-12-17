import path from "node:path";
import { fileURLToPath } from "node:url";

import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig, loadEnv, mergeConfig } from "vite";

import { apiProxy, createBaseConfig } from "@craft-zero/vite-config";

const appRoot = path.dirname(fileURLToPath(import.meta.url));

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, appRoot, "");

  return mergeConfig(createBaseConfig(appRoot), {
    plugins: [react(), tailwindcss()],
    server: {
      proxy: apiProxy(env.VITE_API_URL),
    },
    build: {
      outDir: "dist",
      emptyOutDir: true,
    },
  });
});
