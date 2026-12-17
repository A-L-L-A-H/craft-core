/**
 * Shared Vite configuration for the apps in this monorepo.
 *
 * Each app calls `createBaseConfig(appRoot)` and merges its own settings on
 * top. Aliases are resolved against the *app* root, not this package's
 * location, so a package deep in `node_modules` still resolves correctly.
 */

import path from "node:path";
import type { UserConfig } from "vite";

/** The path to the shared package, relative to the repository root. */
const SHARED_SOURCE = "../../packages/shared/src";
const UI_SOURCE = "../../packages/ui/src";

/**
 * Build the base config for an app.
 *
 * @param appRoot the absolute path of the app directory (usually the folder
 *   containing `vite.config.ts`).
 */
export function createBaseConfig(appRoot: string): UserConfig {
  return {
    resolve: {
      alias: {
        "@shared": path.resolve(appRoot, SHARED_SOURCE),
        "@ui": path.resolve(appRoot, UI_SOURCE),
      },
      // React must resolve to a single copy across the workspace.
      dedupe: ["react", "react-dom"],
    },
    build: {
      sourcemap: true,
      target: "es2022",
    },
    server: {
      port: 5173,
      strictPort: true,
    },
  };
}

/** The default API target used by the dev proxy. */
export const DEFAULT_API_TARGET = "http://127.0.0.1:5150";

/**
 * The proxy entry that forwards `/api` to the Rust server.
 *
 * The path is preserved: the server itself serves under `/api`.
 */
export function apiProxy(target: string = DEFAULT_API_TARGET) {
  return {
    "/api": {
      target,
      changeOrigin: true,
    },
  };
}
