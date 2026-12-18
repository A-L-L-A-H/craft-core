/**
 * API types shared by the web app and the desktop app.
 *
 * These mirror the JSON shapes produced by the Rust server. The collection
 * schema is runtime-defined, so records are open objects rather than fixed
 * interfaces.
 */

/** A record returned by a collection endpoint. */
export interface RowRecord {
  id: number;
  created_at: string;
  updated_at: string;
  [field: string]: unknown;
}

/** Pagination metadata attached to every list response. */
export interface PageMeta {
  page: number;
  per_page: number;
  total: number;
  total_pages: number;
}

/** A page of records. */
export interface Page<T = RowRecord> {
  data: T[];
  meta: PageMeta;
}

/** A single record wrapped in an envelope. */
export interface RecordEnvelope<T = RowRecord> {
  data: T;
}

/** The description of a field, as served by `GET /api/schema`. */
export interface FieldView {
  name: string;
  kind: string;
  required: boolean;
  unique: boolean;
  default: unknown;
  reference: string | null;
}

/** The description of a collection, as served by `GET /api/schema`. */
export interface CollectionView {
  name: string;
  table: string;
  visibility: "public" | "tenant";
  tenant_scoped: boolean;
  team_scoped: boolean;
  fields: FieldView[];
}

/** The schema response. */
export interface SchemaResponse {
  collections: CollectionView[];
}

/** The auth session returned by login. */
export interface Session {
  token: string;
  pid: string;
  name: string;
  is_verified: boolean;
  tenant_id: number | null;
  team_id: number | null;
}

/** The current user. */
export interface CurrentUser {
  pid: string;
  name: string;
  email: string;
  tenant_id: number | null;
  team_id: number | null;
}

/** The body of a login request. */
export interface LoginParams {
  email: string;
  password: string;
}

/** The body of a register request. */
export interface RegisterParams {
  email: string;
  password: string;
  name: string;
}

/** The body of an onboarding start request. */
export interface OnboardingStartParams {
  tenant_name: string;
  workspace_name?: string;
  team_name?: string;
  with_starter_project?: boolean;
}

/** The result of an onboarding start request. */
export interface OnboardingStartResponse {
  tenant_id: number;
  workspace_id: number;
  team_id: number;
  project_id: number | null;
  step: string;
  completed: boolean;
  token: string | null;
}

/** The onboarding state. */
export interface OnboardingState {
  step: string;
  completed: boolean;
  tenant_id: number | null;
  workspace_id: number | null;
  team_id: number | null;
}

/** A labelled count on the dashboard. */
export interface Count {
  label: string;
  count: number;
}

/** The dashboard summary. */
export interface DashboardSummary {
  tasks: Count[];
  tickets: Count[];
  issues: Count[];
  projects: number;
  workspaces: number;
  teams: number;
}

/** A person of the tenant. */
export interface Person {
  /** The numeric id the records refer to. */
  id: number;
  /** The public id. */
  pid: string;
  name: string;
  email: string;
}

/** The people of the caller's tenant. */
export interface People {
  people: Person[];
}

/** One item of work in the inbox. */
export interface InboxItem {
  /** The collection the row belongs to. */
  collection: string;
  /** The row's id. */
  id: number;
  /** The row itself. */
  record: RowRecord;
}

/** The inbox: everything that names the signed-in user. */
export interface Inbox {
  items: InboxItem[];
  total: number;
}

/** A marketplace item. */
export interface MarketplaceItem {
  id: number;
  name: string;
  slug: string;
  description: string | null;
  category: string | null;
  icon: string | null;
  price_cents: number;
  installed: boolean;
}

/** Parameters accepted by a list request. */
export interface ListQuery {
  page?: number;
  per_page?: number;
  sort?: string;
  /** A term to look for in the text columns. */
  search?: string;
  /**
   * Filters as `filter[column]=operator:value`.
   *
   * A list of values becomes the `in` operator, so `{ status: ["todo", "done"] }`
   * asks for either of them.
   */
  filter?: Record<string, string | string[]>;
}
