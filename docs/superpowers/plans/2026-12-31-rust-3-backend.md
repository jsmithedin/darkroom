# Rust Move, Release 3: The Rust Backend Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Python backend with one Rust binary that nobody using the app, a token or Claude can tell apart from it.

**Architecture:** One crate: a library and a thin binary. `services/` holds the rules and the SQL; `api/` and `mcp/` are adapters over it. The Python app is the specification: its own HTTP tests run against the Rust server, and recorded responses are compared field by field, until both agree. Then Python is deleted in the same pull request.

**Tech Stack:** Rust 1.94 or newer (SQLx's minimum), Axum 0.8, Tokio, tower-http, SQLx 0.9 (Postgres, rustls), `rmcp` 3.17, `rust_decimal`, `chrono` with `chrono-tz`, `reqwest` 0.13 (rustls), `jsonwebtoken` 12, `utoipa` 6, `clap`, `tracing`, `thiserror`, `secrecy`. Tests: `cargo nextest`, `cargo llvm-cov`.

**Spec:** `docs/superpowers/specs/2026-12-31-rust-backend-design.md`. Releases 1 and 2 are merged.

## Global Constraints

- **The Python code is the authority on behaviour.** Each task names the Python files it ports. Read them; copy `detail`, `code`, tool descriptions and page text exactly. Where this plan and the Python code disagree, the code wins, unless the spec lists the difference as accepted.
- No schema change. `alembic_version` stays at `0014`.
- Money is integer pence, lengths integer millimetres. EI, times and apertures are `Decimal`, never floats inside the app.
- Lock order in every write that can lower stock: `loaded_rolls` row, then film and format pairs in sorted order, write, assert, commit.
- `unsafe_code = "forbid"`. Clippy `all` and `pedantic` are errors. `unwrap`, `expect`, `panic` and indexing are denied outside tests.
- No SQL built from strings, except `EXPORT_TABLES` names, which come from an allowlist.
- No delete tools in MCP. REST `DELETE` needs a browser session.
- Secrets never reach a log or a `Debug` print. Nothing in production can point sign-in at another provider.
- Local builds use `CARGO_BUILD_JOBS=2`: this machine also runs the live app.
- Backend features on `main` wait until this release is merged.

## Review Focus

Behaviour that the existing tests do not pin and a port is likely to change. Each has a test in the task named.

1. **Numbers sent as text.** Python accepts `"ei": "400"` and `"rolls": "5"` in REST and in MCP, and models do send them. Expected: still accepted. (Task 1: `Lenient` types.)
2. **PATCH with a missing field and PATCH with `null`** mean different things: unchanged, and cleared. Expected: the same, including the 422 for a field that cannot be null. (Task 1: `Patch<T>`.)
3. **The shape of JSON numbers and times.** EI goes out as `400.0`, money as an integer, timestamps end in `Z`, absent values are `null` and not left out. (Task 3: recorded responses.)
4. **Claude reconnecting after a deploy** with a session id the new process has never seen. Expected: 404, so the client starts a new session, not a hang. (Task 2.)
5. **A request that is dropped half-way** while it holds stock locks. Expected: rolled back and the lock released. (Task 7.)

## File Structure

| Path | Responsibility |
|---|---|
| `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `deny.toml` | Crate at the repository root, sources under `backend/` |
| `backend/src/main.rs` | `serve`, `migrate [--to N]`, `healthcheck`, `tools` |
| `backend/src/{config,db,error,security,spa,server}.rs` | Settings, pool and migrations, `AppError`, headers, frontend files, router |
| `backend/src/domain/` | `money.rs`, `units.rs`, `dates.rs`, `input.rs`: pure, no I/O |
| `backend/src/auth/` | `principal`, `sessions`, `csrf`, `google`, `bearer`, `oauth`, `signed` |
| `backend/src/services/`, `api/`, `mcp/` | One file per Python file of the same name |
| `backend/migrations/0014_baseline.sql` | The schema as it stands |
| `backend/tests/api/` | One integration test binary: `main.rs`, `support.rs`, one file per area |
| `backend/examples/test_server.rs` | The real router with a fake Google and `/api/_test/*`; never in the image |
| `backend/tests/conformance/` | Python: the adapter and the recorder. Deleted in Task 12 |

---

### Task 1: Crate, settings, errors, database and commands

**Ports:** `config.py`, `db.py`, `/api/health`, `check_session_secret`, the Alembic migrations

**Produces:**
- `Settings::from_env() -> Result<Settings, ConfigError>`: today's names and defaults; reads `.env`; `ALLOWED_EMAILS` is a JSON list; accepts `postgresql+asyncpg://` as well as `postgresql://`.
- `AppError` (`thiserror`), `impl IntoResponse`: `Unauthenticated`, `Forbidden(String)`, `NotFound(String)`, `Conflict(String)`, `InsufficientStock{..}`, `StockChanged{..}`, `Invalid(Vec<FieldError>)`, `Rejected(String)` (422 with a string `detail`), `Internal`. An internal error is logged with its cause and answers a bare 500.
- `FieldError { loc: Vec<String>, msg: String, kind: &'static str }`, written as `{"loc","msg","type"}`; `ValidJson<T>` and `ValidQuery<T>` extractors.
- `domain::input::{Lenient<T>, Patch<T>}`: `Lenient` reads a number or the same number as text; `Patch<T>` is `Missing`, `Null` or `Value(T)`.
- `db::{connect, migrate, downgrade_to}`; `AppState { pool, settings, oidc: Arc<dyn OidcProvider> }`; `server::router(AppState) -> Router`.

- [ ] **Step 1:** Generate `0014_baseline.sql` from a database migrated by Alembic (`pg_dump --schema-only`, without owners or `alembic_version`), plus the seeded formats and settings row.
- [ ] **Step 2:** Write the failing tests:
  - `baseline_equals_the_python_schema`: `pg_dump --schema-only` of both databases is identical, apart from the two version tables.
  - `adopts_a_database_at_0014`: rows are untouched, `_sqlx_migrations` holds 14, `alembic_version` still says `0014`.
  - `refuses_any_other_alembic_revision` (`0013`), and nothing is written.
  - `refuses_to_go_below_the_baseline`.
  - `lenient_reads_numbers_and_text`: `400`, `"400"` and `"9.50"` parse; `"4oo"`, `true` and `1.5` for an integer do not.
  - `patch_tells_missing_from_null`.
  - `https_needs_a_real_session_secret`; `health_is_503_when_the_database_is_down`.
- [ ] **Step 3:** Run `cargo nextest run`. Expected: FAIL. **Step 4:** Implement. **Step 5:** Expected: PASS, and `cargo clippy --all-targets -- -D warnings` is clean.
- [ ] **Step 6:** `darkroom healthcheck` exits 0 when `/api/health` says `db: true`, else 1; the binary is on `PATH` in the image, because the deploy script calls it by name. `migrate --to N` does what the deploy script expects.
- [ ] **Step 7:** Commit: `feat(rust): crate, settings, errors, migrations and commands`

### Task 2: MCP first, with a real client

The riskiest part, so it is proved before the rest is built.

**Ports:** `mcp/server.py`, `mcp/context.py`, `auth/verifier.py` (personal tokens), `auth/identity.py`

**Produces:** `Principal { user_id, scopes, via, token_id, client_id, csrf_token }` with `has(Scope)`; `auth::bearer::verify(&PgPool, raw, audience: Option<&str>) -> Result<Option<Principal>, AppError>`; `mcp::service(AppState) -> Router`; `Darkroom` (the `rmcp` handler), whose tools get the caller from the request's extensions.

- [ ] **Step 1:** Write the failing tests: no token is 401 with today's `WWW-Authenticate`; a read token can initialise and call `ping`; a token in the query string is refused; a wrong Host is 421 and a wrong Origin is 403; revoked, expired and deactivated users are 401; `an_unknown_session_id_is_404`; both a session client (`2025-06-18`) and a stateless one (`2026-07-28`) can call `ping`.
- [ ] **Step 2:** Implement, with the Host check in our own layer ahead of `rmcp`.
- [ ] **Step 3:** Run the server on a scratch database. Add it to Claude Code under a scratch config directory with a personal token, and have it call `ping`. Restart the server and call again. Expected: both work without re-adding it.
- [ ] **Step 4: Decision point.** If `rmcp` cannot do any of this, stop and bring the owner the choice between a fix upstream and our own small JSON-RPC handler. Write what was found in `docs/notes/rust-mcp.md`.
- [ ] **Step 5:** Commit: `feat(rust): MCP endpoint with token sign-in`

### Task 3: Prove the yardstick on Python

**Produces:** `backend/tests/conformance/`:
- `target.py`: with `DARKROOM_TARGET=<url>`, the `client`, `oidc`, `scoped` and `mcp_env` fixtures talk to a running server over HTTP. Requests keep the public URL (so cookies and Origin behave) while the transport connects to the target. Without it, nothing changes.
- `record.py`: runs one fixed scenario that touches every route and tool, then writes each response as JSON with ids and times replaced by stable labels, and JSON types kept.
- Golden files recorded from Python: `responses.json`, `tools.json` (names, descriptions, input schemas), `routes.json` (method, path, scope).

- [ ] **Step 1:** Write the adapter. Add `_sqlx_migrations` to `KEEP_TABLES`. Mark the tests that call Python functions directly or build their own app (`test_google`, `test_security`, `test_spa`, `test_health`, `test_bulk_maths`, `test_units`, `test_migrations`, `test_purge`, and those in the stats files that pass a date) as `inprocess`; they are rewritten in Rust instead, by the task that ports the code.
- [ ] **Step 2:** Run the adapted suite against the Python app served by uvicorn. Expected: every test passes. This proves the adapter, not the app.
- [ ] **Step 3:** Record the golden files twice. Expected: no difference between the two runs.
- [ ] **Step 4:** Include in the scenario: numbers sent as text, every nullable field empty, a priced and an unpriced spool, a roll with no lens, and each kind of refusal.
- [ ] **Step 5:** Commit: `test: run the API tests against any server and record its answers`

**From here on, each task ends the same way:** the adapted tests for its area pass against Rust; its part of `responses.json` matches; the Rust tests the spec lists for the area are written; clippy is clean; one commit.

### Task 4: Sessions, sign-in and tokens

**Ports:** `auth/{sessions,csrf,google,principal}.py`, `api/{auth,tokens,connections,audit}.py`, `services/{access,tokens,connections,purge,audit}.py`

**Produces:** extractors `Reader`, `Writer`, `BrowserSession` (each holds a `Principal`; CSRF is checked inside, so a handler cannot forget it); `trait OidcProvider { authorization_url, exchange }`; `signed::{seal, open}` (HMAC-SHA256 with an expiry) for the `darkroom_oidc` cookie; `audit::rest_write(..)`; `examples/test_server.rs`.

- [ ] Existing sessions and tokens work: insert rows made by the Python code and use them.
- [ ] ID token checks: signature, issuer, audience, expiry, nonce, and `RS256` only. A token signed with `none` or `HS256` is refused.
- [ ] `every_route_needs_the_scope_it_had`: walks `routes.json` as nobody, a reader, a writer and a browser.
- [ ] Adapted suites: `test_login`, `test_sessions`, `test_tokens`, `test_allowlist`, `test_connections`. Commit: `feat(rust): sign-in, sessions and tokens`

### Task 5: OAuth server

**Ports:** `auth/oauth_server.py`, `api/oauth.py`

- [ ] Port, with the lifetimes (code 60 s, access 3600 s, refresh 30 days), the registration limit kept in Postgres, rotation, and family revocation on replay.
- [ ] `two_exchanges_of_one_code_at_once_issue_one_token`, with parallel requests.
- [ ] Adapted suites: `test_oauth_metadata`, `test_oauth_consent`, `test_oauth_token`, `mcp/test_auth`.
- [ ] Connect Claude Code to the test server with no header, through registration and consent with the fake Google. Record the result in `docs/notes/rust-mcp.md`. Commit: `feat(rust): OAuth server`

### Task 6: Reference data, inventory, settings and the arithmetic

**Ports:** `services/{reference,settings,units}.py`, `schemas/reference.py`, `api/{reference,settings}.py`

**Produces:** `domain::units::{stops_vs_box, format_stops, cassette_mm, bulk_derived}`; `RefKind`; `services::reference::{list_items, create_item, update_item, set_archived, inventory}`; `services::settings::get`.

- [ ] Unit tests carry over the value tables from `test_units` and `test_bulk_maths` and need no database. Rounding is half up; `-0.0` shows as `0`.
- [ ] Adapted suites: `reference/`, `settings/`. Commit: `feat(rust): reference data, inventory and settings`

### Task 7: Stock

**Ports:** `services/{stock,bulk}.py`, `schemas/{stock,bulk}.py`, `api/{stock,bulk}.py`

**Produces:** `stock::{lock_pairs(&mut Transaction, &BTreeSet<Pair>) -> Result<BTreeMap<Pair, i64>>, assert_non_negative(..)}`. Taking a `Transaction` makes it impossible to lock outside one.

- [ ] The concurrency tests use real parallel requests, 20 rounds each: last cassette, opposite moves, a roll against a deleted purchase.
- [ ] `a_dropped_request_releases_its_locks`: abort a client mid-write, then write to the same pair within a second.
- [ ] Adapted suites: `stock/`. Commit: `feat(rust): stock, stocktake and bulk film`

### Task 8: Rolls and loaded cameras

**Ports:** `services/{rolls,loaded}.py`, `schemas/{rolls,loaded}.py`, `api/{rolls,loaded}.py`

- [ ] List rolls with their lenses in at most three queries, whatever the page size.
- [ ] Adapted suites: `rolls/`, `loaded/`. Commit: `feat(rust): rolls and loaded cameras`

### Task 9: Development times, statistics and export

**Ports:** `services/{devtimes,stats,period_stats,export}.py` and their API files

- [ ] Statistics functions take `today` as an argument, as now. Rust versions of the tests that pass a date: the hour after midnight in summer time, 29 February, years with no rolls.
- [ ] Export: byte-for-byte equal CSV for the recorded database, including the apostrophe before `= + - @` and their full-width forms.
- [ ] Adapted suites: `devtimes/`, `export/`, `test_stats`, `test_period_stats`, `test_compare_years`. Commit: `feat(rust): development times, statistics and export`

### Task 10: All MCP tools

**Ports:** `mcp/{read_tools,write_tools}.py`

- [ ] `tools_match_the_python_server`: compares with `tools.json`: names, descriptions, argument names, required arguments, types, limits and choices. Differences in how a schema is written, not in what it allows, are normalised by the test, which lists each rule.
- [ ] List results stay wrapped as `{"result": [...]}`.
- [ ] `darkroom tools` prints the names; `scripts/` and `test_skills` use it.
- [ ] Adapted suites: `mcp/`, `test_token_writes`. Repeat the Claude Code check with `get_stock` and one write. Commit: `feat(rust): MCP tools`

### Task 11: Frontend files, headers and API docs

**Ports:** `spa.py`, `security.py`, `api/docs.py`

- [ ] `..`, encoded `..`, a NUL byte and a symlink out of the folder are all refused.
- [ ] MCP streams pass through the header layer without being buffered.
- [ ] `openapi_lists_every_route`: compares paths and methods with `routes.json`.
- [ ] Adapted suite: `test_api_docs`. `test_spa`, `test_security` and `test_health` build their own app with other settings, so they are rewritten in Rust. Commit: `feat(rust): frontend serving, security headers and API docs`

### Task 12: Swap the repository over

- [ ] **Step 1:** Finish the permanent Rust suite against the spec's test review. Tick each group there: kept, merged or replaced. Coverage is at least 95%.
- [ ] **Step 2:** Run everything against Rust one last time: the adapted suite, then `record.py` compared with `responses.json`. Expected: no failures, and no differences beyond the wording of validation messages. Save both outputs with the pull request.
- [ ] **Step 3:** Delete `backend/app`, `backend/alembic`, the Python tests except `ops/`, the conformance folder, `uv.lock`, `.python-version` and the Python parts of `pyproject.toml`. The deployer tests move to `ops/deploy/tests/`.
- [ ] **Step 4:** CI as the spec sets out, with the four job names unchanged, Postgres as a service, and `Swatinem/rust-cache`. Dependabot: `cargo` in place of `uv`. Add the weekly `cargo deny check advisories`.
- [ ] **Step 5:** Rewrite the backend parts of `CLAUDE.md` and the README. Commit: `feat!: replace the Python backend with Rust`

### Task 13: Image, built on the NUC

- [ ] **Step 1:** `Dockerfile`: frontend; Rust, with dependencies built in their own layer and `ARG CARGO_BUILD_JOBS=2`; then `debian:stable-slim`, uid 1000, `CMD ["darkroom", "serve"]` and no `ENTRYPOINT`, because the deploy script runs `darkroom migrate --to N` in it. Images pinned by digest.
- [ ] **Step 2:** `compose.yaml`: only the `DATABASE_URL` prefix changes.
- [ ] **Step 3:** Time a cold build and a source-only rebuild on the NUC, and watch free memory and the live app's response time meanwhile. Expected: a cold build under 15 minutes, and the live app answering within a second throughout. If not: lower the jobs, drop link-time optimisation, or raise the 30-minute limits (`deployer.py` and `TimeoutStartSec`) **in a release before this one**.
- [ ] **Step 4:** Commit: `feat: build and run the Rust image`

### Task 14: Rehearse, then release

- [ ] **Step 1:** In a scratch project with its own name, network and volumes, restore the newest backup into the current Python release. Record row counts per table and the stock list.
- [ ] **Step 2:** Run the real deploy script against it, pointed at a scratch checkout and state folder, to move to Rust. Expected: healthy, no downgrade, the same counts and stock.
- [ ] **Step 3:** Use an existing session and token, log a roll, and call the Claude tools.
- [ ] **Step 4:** Make the Rust release fail its health check. Expected: the script starts the kept Python build, which shows the same data and the roll from step 3.
- [ ] **Step 5:** Open the pull request. Merge with the owner's go-ahead, at a time that suits them.
- [ ] **Step 6:** Check the live app: health, sign-in on the phone, one roll logged and removed, and the Claude connector used without signing in again. Then remove the scratch project.
