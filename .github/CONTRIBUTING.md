# Contributing to CraftZero

CraftZero is small on purpose: every change is weighed by how light and fast it keeps the board, and how few tokens it costs agents.

- **A bug or an idea:** open an issue first for anything bigger than a small fix.
- **A security problem:** see [SECURITY](SECURITY.md), don't open an issue.
- **License:** [AGPL-3.0](../LICENSE), and so is what you contribute.
- **Conduct:** be kind; see the [code of conduct](CODE_OF_CONDUCT.md).

## Build and test

```sh
cargo test
cargo run -- --home /tmp/k --port 4300   # a throwaway board
```

Before sending a change:

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

For a change to the board, try it in a browser, in light and dark mode.

## What a good change looks like

- **Light.** No new dependency without a strong reason. Measure before and after.
- **Few tokens.** MCP replies stay short plain text.
- **Plain web.** HTML, CSS and JavaScript with no build step.
- **Small commits.** One change per commit, with a short imperative subject.

## The code

| File | Does |
| --- | --- |
| `src/main.rs` | Command line |
| `src/home.rs` | Data folder and `config.toml` |
| `src/schema.sql` | The database schema |
| `src/store.rs` | All SQL |
| `src/mcp.rs` | The MCP tools, over stdio and HTTP |
| `src/web.rs` | The board's HTTP API, and `/mcp` |
| `src/index.html`, `src/app.js`, `src/id.js` | The board UI, built into the binary |
| `src/sync.rs` | `craft-zero sync` |
| `src/share.rs` | `craft-zero share`, `join` and `leave` |
| `src/export.rs` | `craft-zero export` |
| `src/push.rs`, `src/sw.js` | Notifications |
| `src/service.rs` | `craft-zero service` |

## Releases

Releases are built by [cargo-dist](https://github.com/axodotdev/cargo-dist): push a tag like `v0.1.0` and GitHub Actions builds every target and the installer. `.github/workflows/release.yml` is generated: change `dist-workspace.toml` and run `dist generate`, never edit the file by hand.

Before tagging, replace `CHANGELOG.md` with the new version's notes, under the heading `## 1.2.3`. A test fails if it doesn't match the version.

### Publishing to crates.io

Each release is also published to crates.io, so `cargo install craft-zero` works. It is signed in with GitHub's OIDC token, so there is no crates.io token to store, but the repository has to be listed as a trusted publisher once:

1. On crates.io, open the crate, then **Settings → Trusted publishing → Add GitHub publisher**.
2. Fill in the owner `A-L-L-A-H`, the repository `craft-zero`, and the workflow `release.yml`.
3. Save, then publish the next release.

Until that is done, the publish step fails and says `No Trusted Publishing config found`, and the release itself still goes out with every binary.
