# Craft Zero

A multi-tenant work-management product: projects, tasks, tickets and issues,
with a marketplace of templates you can install into your own workspace.

The domain is defined **at runtime**. There is no per-model code generation:
one registry describes the collections, and the API, the database schema and
the user interface are all derived from it. Adding a field to a collection
makes it appear in the API and in the app.

```
┌─────────────────────┐        ┌──────────────────────┐
│  apps/web           │        │  apps/desktop        │
│  React + Vite       │        │  Tauri v2            │
│  schema-driven UI   │        │  runs the same UI    │
└──────────┬──────────┘        └──────────┬───────────┘
           │                              │
           │  HTTP                        │  spawns the sidecar
           ▼                              ▼
     ┌───────────┐                  ┌───────────────┐
     │  /api     │◄─────────────────┤  sidecar      │
     └─────┬─────┘   127.0.0.1      └───────┬───────┘
           │                                │
           ▼                                ▼
     ┌────────────────────────────────────────────┐
     │  crates/server                             │
     │  loco.rs app · generic CRUD · auth        │
     └──────────────────┬─────────────────────────┘
                        ▼
     ┌────────────────────────────────────────────┐
     │  crates/core                               │
     │  collection registry · tenancy scope       │
     │  dynamic queries · schema reconciliation   │
     └──────────────────┬─────────────────────────┘
                        ▼
              SQLite (dev) / Postgres (prod)
```

The desktop app runs the Rust core as a **sidecar process** and points the
same webview at it, so the browser build and the desktop build share one API.

## Layout

```
crates/core/      the domain: registry, tenancy scope, dynamic queries
crates/server/    the loco.rs app: auth, generic CRUD, dashboard, marketplace
apps/web/         the React app (also the Tauri frontendDist)
apps/desktop/     the Tauri v2 shell that starts the sidecar
packages/shared/  the API client and the types mirroring the collections
packages/ui/      the shared components
packages/vite-config/  the shared Vite setup
```

## Running it

You need Rust 1.85+, Node (for Vite) and Bun (as the package manager only —
Bun's own runtime is not used to build the frontend).

```bash
bun install                 # install the frontend dependencies
cargo build --workspace     # build the Rust workspace

# The API on http://127.0.0.1:5150
cargo run -p craft-zero-server -- start

# The web app on http://localhost:5173, proxying /api to the server
bun run dev
```

Or with `just`, if it is installed:

```bash
just dev        # the API and the web app together
just test       # the whole test suite
```

### The desktop app

```bash
bun run tauri:dev
```

The shell starts the sidecar on a free port, hands back a shared secret, and
tells the webview where to find the API. The port and the token travel in the
`LISTENING <port>` line the sidecar prints on stdout.

The sidecar keeps its own SQLite file in the app's data directory, so the
desktop app has its own data — separate from the development database.

Building the desktop app needs a lot of disk (its target directory is several
gigabytes). On a machine that is short of space, point the build elsewhere:

```bash
cd apps/desktop/src-tauri
CARGO_TARGET_DIR=D:/tmp/craft-zero cargo build
```

### Postgres

The same registry runs on Postgres. The DDL builder emits the right types for
each backend, and the integration tests cover it:

```bash
docker run -d --name craft-zero-pg -p 55432:5432 \
  -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=craft_zero \
  postgres:17-alpine

DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/craft_zero \
  cargo test -p craft-zero-core --test postgres
```

Without `DATABASE_URL` those tests skip themselves, so the suite still passes
on a machine with no database.

## The registry

`crates/core/src/lib.rs` lists the collections. Each one names its table, its
fields and how it is scoped:

```rust
Collection::new("tasks", "tasks")
    .field("tenant_id", FieldKind::Int, true)
    .field("project_id", FieldKind::Ref("projects".into()), false)
    .field("title", FieldKind::Text, true)
    .default("status", DefaultVal::Text("todo".into()))
    .tenant_scoped()
```

At boot the registry creates the tables, adds any column that is missing from
a table an older build created, and adds the foreign keys. The collections are
ordered by their references, so a table is always created after the ones it
points at.

`GET /api/schema` serves the registry, which is what drives the frontend: the
table and the form on a collection page are built from the fields the server
declares.

## Tenancy

Every request carries a scope derived from the session, never from the body:

- the **tenant** decides which rows exist for the caller at all
- the **team** narrows a team-scoped collection further

The predicates are applied by the query layer itself — to SELECT, UPDATE and
DELETE alike — so a handler cannot forget one. A client that sends its own
`tenant_id` has it overwritten by the server.

```bash
# The tenant is taken from the token, so a body claiming another tenant is
# ignored: the row lands in the caller's tenant.
curl -X POST http://127.0.0.1:5150/api/collections/tasks \
  -H "authorization: Bearer $TOKEN" \
  -H "content-type: application/json" \
  -d '{"title":"Mine","tenant_id":9999}'
```

## The API

| Route | What it does |
|---|---|
| `GET /api/schema` | the registry, as the frontend sees it |
| `GET/POST /api/collections/{name}` | list and create |
| `GET/PUT/PATCH/DELETE /api/collections/{name}/{id}` | read, update and delete |
| `POST /api/auth/{register,login,forgot,reset,magic-link}` | the session flows |
| `GET /api/auth/current` | the signed-in user and their scope |
| `GET /api/dashboard/summary` | counts per status, taken from the data |
| `GET /api/inbox` | everything that names the signed-in user |
| `GET /api/marketplace` | the templates on offer |
| `POST /api/marketplace/{id}/install` | copy a template into your tenant |
| `GET /api/onboarding/state` | where the setup wizard stands |
| `POST /api/onboarding/start` | create a tenant, team, workspace and project |

A list answers with an envelope:

```json
{ "data": [ ... ], "meta": { "page": 1, "per_page": 20, "total": 3, "total_pages": 1 } }
```

Filters, sorting, searching and paging ride on the query string:
`?page=2&per_page=50&sort=-created_at&filter[status]=eq:todo&search=login`.

`sort` names the column, with a `-` in front for descending. `search` looks
for the term in the text columns of the collection: a number or a date is not
something a reader looks up by typing, so those columns are left out.

A filter names an operator and a value. `eq`, `ne`, `gt`, `gte`, `lt` and
`lte` compare, `like` and `contains` match text, and `in` and `not_in` take a
list. `?filter[status]=in:todo,in_progress` matches a row whose status is
either of them.

### The inbox

One endpoint answers "what is mine?". It gathers the rows across the
collections that refer to a user, the tasks assigned to them, the issues they
own and the comments they wrote, into a single list, newest first. The web
app shows it at `/inbox`, under the name "My Work". Each kind is capped at 25
rows, which is enough to start the day without paging through the whole
tenant.

### Resolved references

A record that points at another row carries the name of that row beside the
id, under the field name with a `_label` suffix:

```json
{ "project_id": 7, "project_id_label": "Getting started" }
```

The people are resolved as well: `assignee_id`, `user_id` and `reporter_id`
come back with the person's name beside them. A table that shows only "3" is
a table nobody can read.

The lookups are made once per target collection per page rather than once per
row, so a page of fifty records costs a handful of queries.

## The interface

A collection page is a search box, a filter on each status-like column, a
sort dropdown and the page controls. The controls are built from the runtime
schema, so a new collection gets them without a frontend change. A filter
picks from the values the column actually holds, so it does not offer a
choice that matches nothing.

The left rail carries the dashboard, the inbox and the collections. The inbox
is the page to start the day from: it is the one place that gathers the work
that names the signed-in user, and the rest of the interface is organised
around collections rather than around people.

## Environment

See `.env.example` for the variables the server reads. The ones that matter:

| Variable | What it does |
|---|---|
| `DATABASE_URL` | the database; SQLite by default |
| `JWT_SECRET` | the base64 secret the tokens are signed with |
| `API_TOKEN` | a shared secret clients must present; empty disables it |
| `PORT`, `BINDING` | where the server listens |
| `VITE_API_URL` | where the web app proxies `/api` to during development |

## Tests

```bash
cargo test --workspace        # the Rust side
cd apps/web && npx tsc --noEmit   # the frontend types
```

The Rust suite covers the tenancy guarantee, the shape of the values the API
returns, the team scoping, and the same registry on Postgres.

## Notes

- Builds need `-j 1` on a small machine: parallel linking can exhaust the
  paging file.
- The desktop sidecar binds `127.0.0.1` only, and asks for a shared secret
  per launch, so nothing else on the machine can reach it.
- **Build on a local disk.** On a network drive the compiler is killed
  part-way through a crate (`STATUS_STACK_BUFFER_OVERRUN`) and the artifacts
  it left behind are corrupt, which shows up later as "only metadata stub
  found" or "internal compiler error". Point the build somewhere local:

  ```bash
  CARGO_TARGET_DIR=C:/cz-target cargo build --workspace -j 1
  ```

  If a build fails that way, `cargo clean` and delete the folder; the
  half-written artifacts are the cause, not the code.
