# Cielata documentation registry

Use this index for desktop, backend and review tooling. The versions below
come from [Cargo.lock](../Cargo.lock), [backend/package-lock.json](../backend/package-lock.json)
and the workflows. Recheck those files after upgrades. A dagger (†) means the
public page could not be read during this check. Use the local fallback or
verify it manually. Other links were opened, which does not establish runtime
compatibility or MCP coverage.

## How to verify a dependency

1. Check the locked version and enabled features in [Cargo.toml](../Cargo.toml)
   or [backend/package.json](../backend/package.json). Rust 2024 is the edition.
   Use `rustc -Vv` to identify the actual compiler.
2. For libraries, use [Context7](https://github.com/upstash/context7) through `context7`.
   Call `resolve-library-id` with the public package name. Check the publisher,
   then use `query-docs` with the matching version ID when available.
   For Neon use `neon_docs.get_doc` with the documentation paths below.
   See the [Neon MCP repository](https://github.com/neondatabase/mcp-server-neon) and [project config](../.codex/config.toml).
   These are lookup routes. No live MCP results were verified for this index.
3. Compare signatures with the exact installed release. For Rust, inspect
   `.tools/cargo/registry/src/<registry>/<crate>-<version>/src/lib.rs` in
   this checkout or the equivalent under CARGO_HOME. For npm, inspect
   `backend/node_modules/<package>/package.json`, README and exported types.
   If a version is missing, report the gap before relying on a newer API.
4. For managed APIs check the deployed service and current public contract.
   Never send repository code, secrets, private URLs or user data to docs tools.

## Desktop and playback

| Dependency and source | What to check |
| --- | --- |
| [Rust Book](https://doc.rust-lang.org/book/) · [std](https://doc.rust-lang.org/std/) · [2024 edition](https://doc.rust-lang.org/edition-guide/rust-2024/) · [Cargo Book](https://doc.rust-lang.org/cargo/) | Language, standard library, build and lockfile behavior |
| [egui 0.31.1](https://docs.rs/egui/0.31.1/egui/) | Widgets, spacing and focus in src/controls.rs |
| [eframe 0.31.1](https://docs.rs/eframe/0.31.1/eframe/) | App lifecycle in src/main.rs |
| [glow 0.16.0](https://docs.rs/glow/0.16.0/glow/) † | OpenGL rendering through eframe |
| [wry 0.53.5](https://docs.rs/wry/0.53.5/wry/) | Embedded views and platform features |
| [tokio 1.54.2](https://docs.rs/tokio/1.54.2/tokio/) † | Async tasks and runtime boundaries |
| [serde 1.0.230](https://docs.rs/serde/1.0.230/serde/) † · [Serde guide](https://serde.rs/) | Serialization and saved-state compatibility |
| [ureq 2.12.1](https://docs.rs/ureq/2.12.1/ureq/) | HTTP requests, headers and timeouts |
| [argon2 0.5.3](https://docs.rs/argon2/0.5.3/argon2/) | Profile PIN hashing in src/profiles.rs |
| [librqbit 9.1.0](https://docs.rs/librqbit/9.1.0/librqbit/) † · [rqbit upstream](https://github.com/ikatson/rqbit) | Torrent behavior and disable-upload in Cargo.toml |
| [rust_cast 0.21.0](https://docs.rs/rust_cast/0.21.0/rust_cast/) † · [Google Cast overview](https://developers.google.com/cast/docs/overview) | Receiver handoff in src/outputs.rs |
| [mpv manual](https://mpv.io/manual/stable/) · [libmpv C API](https://github.com/mpv-player/mpv/blob/master/include/mpv/client.h) | Match src/engine.rs to the loaded library. [Windows preparation](../prepare-player.ps1) selects build 20261210, revision afd386480c. Check the corresponding header before using a symbol from master. |

The five marked Rust releases were present in this checkout's Cargo source cache.

## Backend and identity

| Source | Version and boundary |
| --- | --- |
| [Neon](https://neon.com/docs/introduction) · [PostgreSQL manuals](https://www.postgresql.org/docs/) | Match the server major from an authorized read-only `SHOW server_version` or the Neon console. Check backend/schema.sql and migrations. |
| [Neon Auth](https://neon.com/docs/auth/overview) | Managed sessions. Compare client sign-in and backend/index.mjs session verification. |
| [Neon Functions](https://neon.com/docs/compute/functions/overview) | @neon/functions 0.11.0, @neon/config 1.14.22 and @neon/env 2.1.25. Check backend/neon.ts and installed packages for library and metrics deployment details. |
| [Hono](https://hono.dev/docs/) | 4.13.27. Compare routing, middleware and error handling in backend/index.mjs and backend/metrics.mjs. |
| [node-postgres](https://node-postgres.com/) | pg 8.23.1. Verify pool lifecycle, transactions and parameterized queries against the installed driver. |

## External integrations

| Source | Client contract |
| --- | --- |
| [Trakt API](https://trakt.docs.apiary.io/) † | API v2 in src/library.rs and src/library/trakt_sync.rs. Check headers, authentication and sync payloads. |
| [Stremio add-on protocol](https://github.com/Stremio/stremio-addon-sdk/blob/master/docs/protocol.md) | Catalogs, metadata, streams and subtitles. Check Cinemeta requests in src/discovery.rs and src/calendar.rs. |
| [OpenSubtitles REST reference](https://opensubtitles.stoplight.io/docs/opensubtitles-api) † | Background only. src/player/tracks.rs calls the OpenSubtitles v3 Stremio add-on. Follow the add-on protocol for those requests. |

- [GitHub Releases](https://docs.github.com/en/rest/releases/releases#get-the-latest-release) supplies the latest stable tag and asset digest. Check src/startup.rs and restart-update.ps1 against the ZIP name in package-windows.ps1.

## Automation

- [GitHub Actions](https://docs.github.com/en/actions) covers triggers, permissions and runner behavior.
  Compare [CI](../.github/workflows/pr-ci.yml) and [review](../.github/workflows/agent-review.yml).
- [Ollama generate API](https://docs.ollama.com/api/generate) · [Ollama v0.12.6](https://github.com/ollama/ollama/releases/tag/v0.12.6) · [Qwen2.5 Coder 3B](https://ollama.com/library/qwen2.5-coder:3b).
  Validate request options against the pinned server. The review uses runner-local inference.
- [OpenAI Docs MCP](https://developers.openai.com/learn/docs-mcp) is optional for developer tooling questions.
  It is independent of the runner-local reviewer.
