/**
 * The HTTP client shared by the web app and the desktop app.
 *
 * The only difference between the two hosts is the base URL: in a browser the
 * API is reached through the Vite proxy (or a reverse proxy in production), and
 * in the desktop app it is the local sidecar. Everything else is identical.
 */

import type {
  CollectionView,
  CurrentUser,
  DashboardSummary,
  Inbox,
  People,
  ListQuery,
  LoginParams,
  MarketplaceItem,
  OnboardingStartParams,
  OnboardingStartResponse,
  OnboardingState,
  Page,
  RowRecord,
  RecordEnvelope,
  RegisterParams,
  SchemaResponse,
  Session,
} from "./types";

/** Where the API lives: its base URL and, in the desktop app, its token. */
export interface ApiTarget {
  base: string;
  /** A shared secret required from clients. */
  token?: string | null;
}

/** Something that can provide the API location. */
export type ApiTargetProvider = () => Promise<ApiTarget> | ApiTarget;

/** Where the API lives. Resolved once per client. */
let targetProvider: ApiTargetProvider = () => ({ base: "/api" });
let resolved: ApiTarget | null = null;

/**
 * Configure how the API is found.
 *
 * On the web this stays at the default (`/api`). In the desktop app it is set
 * to a function that asks the Tauri shell for the sidecar's port and token.
 */
export function configureApiTarget(provider: ApiTargetProvider): void {
  targetProvider = provider;
  resolved = null;
}

/** The current API location. */
export async function apiTarget(): Promise<ApiTarget> {
  if (resolved === null) {
    const target = await targetProvider();
    resolved = {
      base: target.base.replace(/\/$/, ""),
      token: target.token ?? null,
    };
  }
  return resolved;
}

/** The token for the current session, if any. */
let authToken: string | null = null;

/** Set the bearer token used for subsequent requests. */
export function setAuthToken(token: string | null): void {
  authToken = token;
}

/** An error returned by the API. */
export class ApiError extends Error {
  constructor(
    public readonly status: number,
    message: string,
    public readonly body: unknown = null,
  ) {
    super(message);
    this.name = "ApiError";
  }
}

/** Options for a request. */
interface RequestOptions {
  method?: string;
  body?: unknown;
  query?: Record<string, string | number | undefined>;
}

/** Build a URL with a query string. */
function buildUrl(base: string, path: string, query?: RequestOptions["query"]): string {
  const url = new URL(`${base}${path}`, "http://craft-zero.local");
  if (query) {
    for (const [key, value] of Object.entries(query)) {
      if (value !== undefined && value !== "") {
        url.searchParams.set(key, String(value));
      }
    }
  }
  return url.pathname + url.search;
}

/** Perform a request and decode the JSON response. */
async function request<T>(path: string, options: RequestOptions = {}): Promise<T> {
  const target = await apiTarget();
  const headers: Record<string, string> = { Accept: "application/json" };
  if (options.body !== undefined) {
    headers["Content-Type"] = "application/json";
  }
  // The session token identifies the user; the sidecar token identifies the
  // process. They travel in separate headers.
  if (authToken) {
    headers.Authorization = `Bearer ${authToken}`;
  }
  if (target.token) {
    headers["X-Craft-Zero-Token"] = target.token;
  }

  const response = await fetch(buildUrl(target.base, path, options.query), {
    method: options.method ?? "GET",
    headers,
    body: options.body === undefined ? undefined : JSON.stringify(options.body),
  });

  const text = await response.text();
  const body = text ? safeJson(text) : null;

  if (!response.ok) {
    const detail =
      body && typeof body === "object"
        ? ((body as { error?: unknown }).error ?? (body as { description?: unknown }).description)
        : undefined;
    const message =
      (detail !== undefined ? String(detail) : "") || text || `request failed with status ${response.status}`;
    throw new ApiError(response.status, message, body);
  }

  return body as T;
}

/** Parse JSON, returning the raw text when it is not valid JSON. */
function safeJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

/** Flatten list parameters into query keys. */
function listQuery(query: ListQuery = {}): Record<string, string | number | undefined> {
  const flat: Record<string, string | number | undefined> = {
    page: query.page,
    per_page: query.per_page,
    sort: query.sort,
    search: query.search,
  };
  for (const [column, value] of Object.entries(query.filter ?? {})) {
    // A list of values asks for any of them, which the server reads as the
    // `in` operator.
    flat[`filter[${column}]`] = Array.isArray(value) ? value.join(",") : value;
  }
  return flat;
}

/** The typed API surface. */
export const api = {
  // ---- Auth --------------------------------------------------------------
  async register(params: RegisterParams): Promise<null> {
    return request<null>("/auth/register", { method: "POST", body: params });
  },

  async login(params: LoginParams): Promise<Session> {
    const session = await request<Session>("/auth/login", { method: "POST", body: params });
    setAuthToken(session.token);
    return session;
  },

  async current(): Promise<CurrentUser> {
    return request<CurrentUser>("/auth/current");
  },

  logout(): void {
    setAuthToken(null);
  },

  // ---- Schema ------------------------------------------------------------
  async schema(): Promise<SchemaResponse> {
    return request<SchemaResponse>("/schema");
  },

  async collections(): Promise<CollectionView[]> {
    return (await this.schema()).collections;
  },

  // ---- Generic collections ----------------------------------------------
  async list(collection: string, query: ListQuery = {}): Promise<Page> {
    return request<Page>(`/collections/${collection}`, { query: listQuery(query) });
  },

  async get(collection: string, id: number): Promise<RowRecord> {
    const envelope = await request<RecordEnvelope>(`/collections/${collection}/${id}`);
    return envelope.data;
  },

  async create(collection: string, values: Record<string, unknown>): Promise<RowRecord> {
    const envelope = await request<RecordEnvelope>(`/collections/${collection}`, {
      method: "POST",
      body: values,
    });
    return envelope.data;
  },

  async update(
    collection: string,
    id: number,
    values: Record<string, unknown>,
  ): Promise<RowRecord> {
    const envelope = await request<RecordEnvelope>(`/collections/${collection}/${id}`, {
      method: "PATCH",
      body: values,
    });
    return envelope.data;
  },

  async remove(collection: string, id: number): Promise<{ deleted: boolean; id: number }> {
    return request<{ deleted: boolean; id: number }>(`/collections/${collection}/${id}`, {
      method: "DELETE",
    });
  },

  // ---- Dashboard ---------------------------------------------------------
  async dashboard(): Promise<DashboardSummary> {
    return request<DashboardSummary>("/dashboard/summary");
  },

  // ---- People -------------------------------------------------------------
  async people(): Promise<People> {
    return request<People>("/people");
  },

  // ---- Inbox -------------------------------------------------------------
  async inbox(): Promise<Inbox> {
    return request<Inbox>("/inbox");
  },

  // ---- Marketplace -------------------------------------------------------
  async marketplace(): Promise<MarketplaceItem[]> {
    const response = await request<{ data: MarketplaceItem[] }>("/marketplace");
    return response.data;
  },

  async install(itemId: number): Promise<{ item_id: number; install_id: number; created: string[] }> {
    return request(`/marketplace/${itemId}/install`, { method: "POST" });
  },

  // ---- Onboarding --------------------------------------------------------
  async onboardingState(): Promise<OnboardingState> {
    return request<OnboardingState>("/onboarding/state");
  },

  async startOnboarding(params: OnboardingStartParams): Promise<OnboardingStartResponse> {
    const result = await request<OnboardingStartResponse>("/onboarding/start", {
      method: "POST",
      body: params,
    });
    // The server hands back a token scoped to the new tenant.
    if (result.token) {
      setAuthToken(result.token);
    }
    return result;
  },
};

/** Read the saved token from storage. */
export function savedToken(storage: Pick<Storage, "getItem"> | null): string | null {
  if (!storage) return null;
  return storage.getItem("craft-zero.token");
}

/** Persist or clear the token. */
export function saveToken(storage: Pick<Storage, "setItem" | "removeItem"> | null, token: string | null): void {
  if (!storage) return;
  if (token) {
    storage.setItem("craft-zero.token", token);
  } else {
    storage.removeItem("craft-zero.token");
  }
}
