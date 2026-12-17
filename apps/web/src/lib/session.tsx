import {
  api,
  configureApiTarget,
  savedToken,
  saveToken,
  setAuthToken,
  type CurrentUser,
} from "@shared/index";
import { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";

/** What the session context exposes. */
interface SessionValue {
  user: CurrentUser | null;
  /** True while the stored token is being exchanged for a user. */
  loading: boolean;
  signIn: (email: string, password: string) => Promise<void>;
  signOut: () => void;
  /** Re-read the current user, e.g. after onboarding changed the scope. */
  refresh: () => Promise<void>;
}

const SessionContext = createContext<SessionValue | null>(null);

/** How long to wait for the sidecar to report its port. */
const SIDECAR_READY_TIMEOUT_MS = 15_000;

/** How long to wait between attempts to read the sidecar's port. */
const SIDECAR_POLL_INTERVAL_MS = 250;

/**
 * Provide the session to the app.
 *
 * The token lives in local storage so a reload keeps the session; the desktop
 * app additionally asks the Tauri shell for the API base URL.
 */
export function SessionProvider({ children }: { children: React.ReactNode }) {
  const [user, setUser] = useState<CurrentUser | null>(null);
  const [loading, setLoading] = useState(true);

  // Resolve the API location once: the browser uses the proxy, the desktop app
  // uses the sidecar's port and token.
  useEffect(() => {
    configureApiTarget(async () => {
      if (typeof window === "undefined") return { base: "/api" };

      // `__TAURI_INTERNALS__` is injected by the desktop shell regardless of
      // the `withGlobalTauri` setting, so it is the reliable marker. The
      // `__TAURI__` global only exists when that setting is on.
      const bridge = (window as { __TAURI_INTERNALS__?: { invoke?: unknown } })
        .__TAURI_INTERNALS__;
      const invoke = bridge?.invoke as
        | ((cmd: string) => Promise<unknown>)
        | undefined;
      if (!invoke) return { base: "/api" };

      try {
        // The sidecar prints the port it bound to on stdout, which the shell
        // reads and hands back. The webview can start before that happens, so
        // the port is polled until it is known.
        const base = await waitForSidecarBase(invoke);
        const token = await invoke("api_token");
        return { base, token: (token as string | null) ?? null };
      } catch {
        // The shell is there but did not answer. The desktop app has no
        // proxy, so there is no sensible fallback: the request fails instead
        // of quietly reaching another server.
        throw new Error("the desktop shell did not report the sidecar's address");
      }
    });
  }, []);

  // Restore a saved session.
  useEffect(() => {
    let cancelled = false;

    const token = savedToken(window.localStorage);
    if (!token) {
      setLoading(false);
      return;
    }

    setAuthToken(token);
    api
      .current()
      .then((current) => {
        if (!cancelled) setUser(current);
      })
      .catch(() => {
        // The token is no longer valid: drop it and show the sign-in screen.
        saveToken(window.localStorage, null);
        setAuthToken(null);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, []);

  const signIn = useCallback(async (email: string, password: string) => {
    const session = await api.login({ email, password });
    saveToken(window.localStorage, session.token);
    setAuthToken(session.token);
    const current = await api.current();
    setUser(current);
  }, []);

  const signOut = useCallback(() => {
    saveToken(window.localStorage, null);
    setAuthToken(null);
    api.logout();
    setUser(null);
  }, []);

  const refresh = useCallback(async () => {
    const current = await api.current();
    setUser(current);
  }, []);

  const value = useMemo<SessionValue>(
    () => ({ user, loading, signIn, signOut, refresh }),
    [user, loading, signIn, signOut, refresh],
  );

  return <SessionContext.Provider value={value}>{children}</SessionContext.Provider>;
}

/** Read the session. */
export function useSession(): SessionValue {
  const value = useContext(SessionContext);
  if (!value) {
    throw new Error("useSession must be used inside a SessionProvider");
  }
  return value;
}

/**
 * Wait for the sidecar to report the port it bound to.
 *
 * The shell only learns the port after the sidecar prints it, which happens a
 * moment after the window opens. Until then the shell answers with an empty
 * string, so this polls until a real URL shows up.
 */
async function waitForSidecarBase(
  invoke: (cmd: string) => Promise<unknown>,
): Promise<string> {
  const deadline = Date.now() + SIDECAR_READY_TIMEOUT_MS;

  for (;;) {
    const base = String(await invoke("api_base") ?? "").trim();
    if (base) return base;

    if (Date.now() >= deadline) {
      // The sidecar did not report its port in time. The desktop app has no
      // proxy to fall back to, so the failure is passed on rather than
      // sent to the wrong address.
      throw new Error("the sidecar did not report its port in time");
    }

    await new Promise((resolve) => {
      setTimeout(resolve, SIDECAR_POLL_INTERVAL_MS);
    });
  }
}
