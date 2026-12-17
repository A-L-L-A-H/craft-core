## Context

`craft-zero` is an empty directory — greenfield. Goal: a **polyglot monorepo** for a multi-tenant work-management product. A Rust backend (loco.rs/axum) with a **runtime-defined collection registry** (PocketBase-style autocrud, no per-model codegen), a React+Vite web app, and a Tauri v2 desktop wrapper running the Rust core as a **sidecar process** so the *same* HTTP API serves both web and desktop.

Research findings that shape the design:
- **loco-rs 1.4.0** = Axum 0.8 / sea-orm 2.0, no macros: `impl Hooks for App` in `src/app.rs`, plain Axum handlers registered via a `Routes` struct, `#[debug_handler]`, `ctx.db` is a public field, JWT via the `auth::JWT` extractor with custom claims.
- **sea-orm 2.0** has `sea_orm::dynamic` for runtime schemas but flags it unstable → use stable **sea-query 1.0** `Query`/`Schema` builders for dynamic DDL+DML with `Alias` columns, executed via `ConnectionTrait::query_all` / `execute`.
- **Bun** must be package-manager-only — run Vite on Node (Bun's installer has known optional-native-dep bugs that break esbuild/rollup under Vite).
- Loco's **`multi-tenancy`** feature (`TenantEntity`/`in_tenant`/`set_tenant`) is entity-based; a runtime registry needs tenant scoping injected into the query builder instead — same guarantee, applied generically.

## Stack

Rust: loco-rs 1.4 (`cli`, `with-db`, `db-sqlite`, `db-postgres`, `auth`, `worker`, `cache_inmem`, `compression`), sea-orm 2.0, sea-query 1.0, axum 0.8 · Frontend: React + TS + Vite 7 + Tailwind + shadcn/ui + TanStack Query/Router · Desktop: Tauri v2 sidecar · PM: Bun workspaces (Node runtime for Vite) · DB: SQLite (dev/desktop) + Postgres (prod)

## Layout

```
craft-zero/
├─ Cargo.toml                    # rust workspace: crates/*
├─ package.json                  # bun workspaces: apps/*, packages/*
├─ crates/
│  ├─ core/                      # domain: registry, tenancy scope, collection defs
│  │  └─ src/{lib,schema,registry,scope,query,error}.rs
│  └─ server/                    # loco app (loco new --assets none --path crates/)
│     ├─ config/{development,production,test}.yaml
│     ├─ migration/              # users/auth tables
│     └─ src/{app,lib}.rs, bin/{main,serve}.rs, controllers/, models/, tasks/, workers/
├─ apps/
│  ├─ web/                       # Vite React app (also the Tauri frontendDist)
│  └─ desktop/                   # Tauri v2 (src-tauri/ spawns the sidecar)
├─ packages/
│  ├─ shared/                    # TS types mirroring collections + api client
│  ├─ ui/                        # shadcn/ui components
│  └─ vite-config/               # shared createBaseConfig(root)
└─ README.md, .env.example, justfile
```

## Rust core — the collection registry

`crates/core/src/schema.rs` defines the domain as **data**, not codegen:

```rust
pub struct Collection {
    pub name: &'static str,        // "tasks"
    pub table: &'static str,
    pub fields: &'static [Field],
    pub tenant_scoped: bool,
    pub team_scoped: bool,
}
pub struct Field {
    pub name: &'static str,
    pub kind: FieldKind,            // Text | Int | Float | Bool | DateTime | Json | Uuid | Ref(&'static str)
    pub required: bool,
    pub unique: bool,
    pub default: Option<DefaultVal>,
}
```

`registry.rs` holds a `HashMap<&str, Collection>` built once at boot.

**Collections**: `tenants`, `users` (Loco auth entity), `teams`, `team_members`, `workspaces`, `workspace_members`, `projects`, `tasks`, `task_comments`, `tickets`, `issues`, `trackers`, `tracker_statuses`, `marketplace_items`, `marketplace_installs`, `onboarding_states`.

**DDL at boot** — `crates/core/src/schema.rs` builds `CREATE TABLE IF NOT EXISTS` via `sea_query::schema::*` against `db.get_database_backend()`, so one registry works on SQLite and Postgres. Loco's own `migration/` still owns the `users`/auth tables (Loco's auth controller expects `models/_entities/users`).

**`scope.rs`** — `Scope { tenant_id, team_id }` from JWT claims; `query.rs` appends `tenant_id = ?` / `team_id = ?` predicates to *every* SELECT/UPDATE/DELETE. This is the tenancy guarantee for a generic endpoint: cross-tenant rows are invisible, and writes get the tenant id injected server-side (never accepted from the request body).

**`query.rs`** — dynamic statement builders via `sea_query::Query::{select,insert,update,delete}` + `Alias::new(col)`:
- list: `?page`, `?per_page`, `?sort=-created_at`, `?filter[col]=eq:value` → envelope `{ data, meta: { page, perPage, total } }`
- read/create/update/delete, all scoped by `Scope`

## Rust server — loco app

- `src/app.rs`: `impl Hooks for App` — `boot` → `create_app::<Self, Migrator>`, `routes` → `AppRoutes::with_default_routes().add_route(...)`, `middlewares` (CORS for the web origin), `register_tasks`, `seed`.
- `src/controllers/`:
  - `collections.rs` — generic `/api/collections/{name}` (list/show/create/update/delete). **Auth required on every route**; unknown collection names → 404.
  - `auth.rs` — Loco's generated login/register/current, extended with `tenant_id` + `team_id` custom claims in the JWT.
  - `onboarding.rs` — `POST /api/onboarding/start` creates tenant + workspace + team + starter project; `GET /api/onboarding/state` drives the wizard.
  - `dashboard.rs` — `GET /api/dashboard/summary` aggregates counts by status/priority over tasks, tickets, issues.
  - `marketplace.rs` — `GET /api/marketplace`, `POST /api/marketplace/{id}/install` (copies a template into the tenant).
  - `schema.rs` — `GET /api/schema` returns the registry (drives the frontend's dynamic forms/tables).
- `src/bin/serve.rs` — **sidecar entry point**: parses `--port/--token/--db`, sets env (`PORT`, `BINDING=127.0.0.1`, `JWT_SECRET`, `DATABASE_URL`), delegates to `loco_rs::cli::main::<App, Migrator>()` so there is one boot path. Fallback if the CLI refuses custom args: hand-rolled `axum::serve` over the same router.
- `src/bin/main.rs` — `cargo loco start` for web/dev.
- Per-launch bearer token: a Loco middleware rejects requests without it when `server.token` is set in config.

## Frontend

- `apps/web` — React + Vite 7 + Tailwind + shadcn/ui; TanStack Router (file-based) and TanStack Query.
- `packages/shared` — TS types mirroring the registry collections + the API client. Base URL runtime-resolved: `window.__TAURI__ ? await getApiBase() : '/api'` — one client, two transports.
- `packages/vite-config` — `createBaseConfig(appRoot)` with `@shared` alias + `resolve.dedupe`; apps merge `server.proxy` → `http://127.0.0.1:5150` for `/api`.
- Thin UI, one page per concept: Dashboard, Workspaces, Projects, Tasks, Tickets, Issues, Trackers, Teams, Marketplace, Onboarding wizard, Settings.
- Generic `<DataTable collection="tasks">` + `<RecordForm collection="tasks">` driven by `GET /api/schema` — the runtime registry pays off on the frontend too.

## Desktop (Tauri v2)

- `apps/desktop/src-tauri/tauri.conf.json`: `devUrl: http://localhost:5173`, `frontendDist: ../../web/dist`, `bundle.externalBin: ["binaries/craft-zero-server"]`, CSP `connect-src` includes `http://127.0.0.1:*`.
- `src-tauri/src/lib.rs`: on setup, generate a token, set env, `Command.sidecar("craft-zero-server").args(["--port","0","--token",…])`, read the chosen port back, expose it via a Tauri command (`get_api_base`). Binds **127.0.0.1 only**.
- `src-tauri/capabilities/default.json`: `core:default`, `http:default` scoped to `http://127.0.0.1:*/*`, `shell:allow-spawn` + `shell:allow-execute` scoped to the sidecar with arg validators, `store:default`.
- Sidecar binary filename must carry the target triple (`craft-zero-server-x86_64-pc-windows-msvc.exe`).

## Implementation order

1. Root scaffolding: Cargo workspace, Bun workspace, `.gitignore`, `.env.example`, README.
2. `crates/core` — registry, schema DDL builder, scope, dynamic query builder + unit tests.
3. `crates/server` — `loco new --name server --db sqlite --bg async --assets none --path crates/`, wire `Hooks`, add controllers, `serve` bin.
4. `packages/shared` + `packages/vite-config` + `packages/ui`.
5. `apps/web` — router, providers, schema-driven table/form, pages.
6. `apps/desktop` — Tauri scaffolding, sidecar spawn, capabilities.
7. Root scripts: `bun run dev` (web), `bun run tauri dev`, `cargo run -p server`.

## Verification

- `cargo test -p craft-zero-core` — registry/DDL/scope unit tests, including a cross-tenant leak test (tenant-A query must not return tenant-B rows).
- `cargo run -p craft-zero-server`, then: `curl /api/schema`; `POST /api/auth/login` (capture token); `POST /api/collections/tasks` with a `tenant_id` in the body → **must be ignored/overridden** server-side; `GET /api/collections/tasks` returns the envelope; a tenant-A token must not see tenant-B rows.
- `bun install && bun run build` in `apps/web` — typecheck + Vite build pass.
- `bun run tauri dev` — window loads, sidecar spawns, login works against the sidecar port.
- `cargo loco db migrate` against Postgres (`DATABASE_URL`) to confirm the DDL builder emits valid Postgres SQL, not just SQLite.

## Risks

- `sea_orm::dynamic` is flagged unstable → plan uses stable `sea_query` builders instead.
- Bun's optional-native-dep bug with esbuild/rollup → Bun is package manager only; Vite runs on Node.
- Tauri v2 sidecars require the target triple in the filename → build script must copy/rename per target.
- `sea_query::Schema` DDL differs subtly between SQLite and Postgres (UUID/JSON types) → backend-aware DDL builder, covered by the Postgres verification step.

Sources: [loco-rs crates.io](https://crates.io/api/v1/crates/loco-rs) · [Loco feature flags](https://loco.rs/docs/reference/feature-flags) · [Loco Hooks](https://loco.rs/docs/reference/hooks/) · [Loco multi-tenancy](https://loco.rs/docs/how-to/multi-tenancy/) · [Loco JWT auth](https://loco.rs/docs/how-to/jwt-auth/) · [Loco config](https://loco.rs/docs/reference/configuration/) · [Loco middleware](https://loco.rs/docs/reference/middleware/) · [sea-orm dynamic](https://docs.rs/sea-orm/2.0.4/sea_orm/dynamic/index.html) · [sea-orm ConnectionTrait](https://docs.rs/sea-orm/2.0.4/sea_orm/trait.ConnectionTrait.html) · [sea-query Query](https://docs.rs/sea-query/1.0.0/sea_query/query/struct.Query.html) · [Tauri v2 config](https://v2.tauri.app/reference/config/) · [Tauri v2 capabilities](https://v2.tauri.app/security/capabilities/) · [Tauri v2 sidecar](https://v2.tauri.app/develop/sidecar/) · [Bun workspaces](https://bun.com/docs/pm/workspaces) · [Vite shared options](https://vite.dev/config/shared-options.html) · [Vite server options](https://vite.dev/config/server-options.html)