# The commands for working on craft-zero.
#
# Run `just` on its own to see them all.

# The API and the web app, together.
#
# The server runs in the background so the web app can start alongside it.
dev:
    @cargo run -p craft-zero-server -- start & \
        sleep 3 && bun run dev; \
        kill %1 2>/dev/null || true

# The API on its own.
server:
    cargo run -p craft-zero-server -- start

# The web app on its own.
web:
    bun run dev

# The desktop app, with the sidecar.
desktop:
    bun run tauri:dev

# The whole test suite.
test:
    cargo test --workspace -j 1
    cd apps/web && npx tsc --noEmit

# The Rust tests against a real Postgres.
#
# The container is started if it is not running already; the tests skip
# themselves when DATABASE_URL is not set.
postgres:
    @docker ps --filter name=craft-zero-pg --format '{{.Names}}' | grep -q craft-zero-pg || \
        docker run -d --name craft-zero-pg -p 55432:5432 \
            -e POSTGRES_PASSWORD=postgres -e POSTGRES_DB=craft_zero \
            postgres:17-alpine
    DATABASE_URL=postgres://postgres:postgres@127.0.0.1:55432/craft_zero \
        cargo test -p craft-zero-core --test postgres -j 1

# The Postgres container, stopped and removed.
postgres-down:
    docker rm -f craft-zero-pg

# Build everything.
build:
    cargo build --workspace -j 1
    bun run build

# The types, checked.
typecheck:
    cargo build --workspace -j 1
    bun run typecheck

# A fresh database, with the marketplace seeded.
reset-db:
    rm -f crates/server/craft_zero_development.sqlite
    cargo run -p craft-zero-server -- start

# Lint the Rust code.
lint:
    cargo clippy --workspace --all-targets -j 1

# Format the Rust code.
fmt:
    cargo fmt --all
