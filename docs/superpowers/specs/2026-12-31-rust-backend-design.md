# Rust backend: design

Date: 2026-12-31. Status: approved 2026-12-31.

## Why

The owner wants Darkroom's backend in Rust, replacing the Python one in production, to the same standard as today or better: tests, linting, GitHub Actions and deployment included. The test suite is reviewed on the way, so redundant tests are not ported.

**Goals**

- One Rust binary serves the REST API, the MCP server, sign-in, OAuth and the built frontend.
- The frontend, existing sessions, access tokens, connected apps and Claude skills keep working with no change by the user.
- The image that runs on the NUC is the one CI tested.
- Every step can be rolled back, including the switch from Python.
- A smaller, faster test suite that protects the same behaviour.

**Non-goals:** new features; schema changes; a frontend rewrite; porting the deploy script (`ops/deploy/deployer.py`), the backup scripts or the skill scripts, which are not part of the backend.

**Anti-goals:** a big switch that cannot be undone; losing or altering data; two backends living side by side; a Rust suite that only repeats what the compiler already proves.

## Approaches

1. **Full port on one branch, switched in one release (chosen).** Production stays on Python until the port passes the existing API tests. One switch, rehearsed on a restored backup.
2. One area at a time behind a proxy. Each step is smaller, but two processes would share sessions, stock locks and the MCP endpoint for weeks. Too much machinery for a single-user app.
3. Rust extensions called from Python. Keeps both toolchains forever and does not give a Rust backend.

## What must stay the same

- Every path, method, status code, JSON field, header and cookie the frontend, Claude or a token user can see. The `detail` strings and `code` values of refusals are part of this.
- The OAuth and token formats (`drk_`, `dro_`, `drr_`) and their SHA-256 hashes in the database, so nobody signs in again.
- MCP tool names, arguments, descriptions, structured results and refusal text.
- The rules in `CLAUDE.md`: money in pence and lengths in millimetres, both integers; exact decimals for EI and times; the lock order (loaded roll row, then film and format pairs in sorted order, write, assert, commit); no delete tools; deletes need a browser session; exports are an allowlist.
- The `.env` file: same variable names and formats, so nothing on the server needs editing. `compose.yaml` changes only the `DATABASE_URL` prefix, inside the same release.
- Security headers, CSRF checks, Host and Origin checks, start-up refusal of a placeholder secret.

**Accepted differences**

- The wording of field validation messages. Pydantic wrote those. The status stays 422 and the body stays `{"detail": [{"loc", "msg", "type"}]}`, which is what the frontend reads.
- The generated OpenAPI document differs in detail but lists the same endpoints, still behind sign-in.
- A wrong Host on `/mcp` is still refused with 421 as today. The Rust MCP library answers 403, so our own check runs first.

## The parts

| Concern | Choice | Reason |
|---|---|---|
| HTTP | Axum on Tokio, `tower-http` | The usual choice; the MCP library plugs into it |
| Database | SQLx, plain SQL, checked at compile time | The Python code relies on Postgres features (advisory locks, a view, `citext`) that an ORM would hide |
| MCP | `rmcp` (the official Rust SDK) 3.x | Supports sessions for older clients and the stateless 2026-07-28 protocol, plus host and origin checks |
| Numbers | `rust_decimal` | Exact EI, times and apertures |
| Google sign-in | `reqwest` (rustls) and `jsonwebtoken` | One provider and one flow; the full OpenID crate is still pre-release |
| API docs | `utoipa` | Generated from the handlers |
| Errors | One `AppError` enum | The compiler makes sure each refusal has a status, for REST and for MCP |

Exact versions are pinned by `Cargo.lock`.

### Layout

```
Cargo.toml, Cargo.lock, rust-toolchain.toml, clippy.toml, rustfmt.toml, deny.toml
backend/
  src/
    main.rs         commands: serve, migrate, healthcheck, tools
    config.rs  db.rs  error.rs  security.rs  spa.rs
    auth/           sessions, csrf, google, oauth, principal
    domain/         pure types and maths (stops, bulk film, dates); no I/O
    services/       rules and SQL, one file per area; the only place that writes
    api/            REST adapters
    mcp/            MCP adapters
  migrations/
  tests/            HTTP and MCP tests against real Postgres
.sqlx/              checked-in query data, so builds need no database
```

One crate, as a library plus a thin binary. A workspace would add ceremony with no second consumer. `services/` stays the single home of rules; REST and MCP remain thin.

### Best practice, as enforced

- `unsafe_code = "forbid"`; Clippy `all` and `pedantic` with a short, commented list of exceptions; `unwrap`, `expect` and `panic` denied outside tests.
- New types where a mix-up would do damage: `Pence`, `Millimetres`, `FilmId`, `FormatId` and so on.
- Handlers cannot forget sign-in: scope is an extractor type (`Reader`, `Writer`, `BrowserSession`) and a test walks the route table.
- `tracing` logs, with a request id. Secrets are held in a type that does not print.
- Graceful shutdown on SIGTERM.

## Database and migrations

The live schema is at Alembic revision `0014`. The first Rust release changes nothing in it.

- `backend/migrations/0014_baseline.sql` creates the schema as it stands at `0014`. A test compares it with a dump produced by the Python migrations while both exist.
- SQLx records versions in `_sqlx_migrations`. On first start against an existing database, `migrate` sees `alembic_version = 0014`, records the baseline as applied and runs nothing. Any other Alembic revision stops with a clear message.
- **`alembic_version` stays in place at `0014`**, so the last Python release can still start after a rollback.
- The baseline has no downgrade, and the tool refuses to go below it: undoing it would drop everything. Later migrations each need a working downgrade, as now.
- A backup from before `0014` has to be opened with a Python release first. Backups are kept 14 days, so this stops mattering quickly.

## Deployment

### A trap in the current script

The deploy script checks health by running Python inside the app container, and undoes migrations with Alembic. A running deploy also uses the copy of the script it started with. So if one release changed both the script and the app, the old script would run its Python check in a Rust image, see a failure and roll back. The script has to be released first.

### Order

1. **Clean-up (Python).** Retire the sheet importer (#139) and make the test cuts below. `import_ledger` stays in the database.
2. **Deploy script and image publishing (still Python).**
   - The `image` job pushes `ghcr.io/jsmithedin/darkroom:<commit>` on pushes to `main` only, after its checks pass. Only that job gets `packages: write`.
   - The deploy script passes the commit as `APP_TAG`. Compose then downloads the image when `compose.yaml` names one that is not on the NUC, and builds when it does not name one, so older releases can still start.
   - This is two pull requests: the script and publishing first, then `compose.yaml` naming the image, once the package is public. The download path is then proved with Python before Rust depends on it.
   - The health check tries `darkroom healthcheck` and falls back to the Python probe when that command does not exist. Migrations work the same way.
   - It compares database revisions as numbers from whichever version table is current, so `0014` under Alembic equals the Rust baseline and **the switch never triggers a downgrade**.
   - It removes images older than the last three releases (#133), since pulled images add up.
   - One manual step: make the new package public on GitHub, then confirm that the NUC can pull it.
3. **Rust release.** Swaps `backend/`, `Dockerfile`, `compose.yaml` and CI in one pull request.
4. **Tidy**, after two quiet weeks: remove the Python fallbacks from the deploy script.

### Image

Three stages: frontend build, Rust build with cached dependencies, then `debian:stable-slim` with the binary, the built frontend and CA certificates. It runs as uid 1000, as now. Base images are pinned by digest, which Dependabot updates (part of #131).

### Rehearsal before step 3 merges

On a copy, never the live stack: restore the newest backup into a scratch project, start the current Python release, switch to the Rust image, sign in with an existing session and token, use the Claude tools, then roll back to Python and check that it starts and shows the same data. Record row counts and the stock table before and after.

## GitHub Actions

The four job names stay: `backend`, `frontend`, `image`, `skills`. Branch protection and the deploy script depend on them.

- `backend`: `cargo fmt --check`; Clippy with warnings as errors; `cargo sqlx prepare --check` against a Postgres 16 service; `cargo nextest`; coverage floor of 95% with `cargo llvm-cov`; `cargo deny` for advisories, licences and sources.
- `image`: builds the image, checks it starts and passes `healthcheck` against a real Postgres, runs the backup self-test, checks that compose publishes no ports, then publishes on `main`.
- `skills`: as now, plus a check of skill tool names against `darkroom tools`, and the deploy script's tests, which stay in Python.
- `frontend`: unchanged.
- Dependabot: `cargo` replaces `uv`.
- A new advisory should not block an unrelated fix, so `cargo deny check advisories` also runs weekly on `main`, and fails pull requests only when they change `Cargo.lock`.

## Tests

### How equivalence is proved

The Python tests drive the app in-process. A small adapter lets the same tests drive a running server over HTTP, with a fake Google and direct SQL where they used Python models. The fake Google is passed in when the server is built, from a test-only program: production has no setting that could point sign-in elsewhere. They run first against Python, to prove the adapter, then against Rust until they pass. The adapter and the Python tests are deleted in the Rust pull request once the Rust suite covers the same list.

### The permanent Rust suite

- `domain/`: plain unit tests with no database.
- HTTP and MCP: each test gets its own database cloned from a migrated template, so tests run in parallel and need no clean-up between them.
- Concurrency tests for stock and loaded rolls use real parallel requests.

### Review of the current backend suite

813 test cases on `main` once #175 is merged, 97% line coverage. Every test was run with per-test line coverage to check the proposals below.

**Keep as they are.** Stock never going negative and its concurrency, developing a loaded roll, OAuth codes and refresh rotation, sessions, Google token checks, stats rules, and the deploy script's 40 tests (1.2 seconds in total, and the only thing guarding deploys).

**Go with the code they test (130 cases).** The sheet importer's tests.

**Cut: another test already proves it (29 cases).** Without the importer, removing these leaves every covered line covered. Line coverage alone was not enough: breaking the code on purpose showed that `test_bulk_rolls::test_several_loads_add_up` is the only test that notices when a spool's loads are not added up, so it stays.

| Tests | Already proved by |
|---|---|
| `test_principal` (6) | the read and write scope tests in `test_tokens` |
| `test_units::test_format_stops` (6) | `test_stops_vs_box`, which checks the same text |
| `test_oauth_token`: `test_access_token_expires_after_3600s`, `test_replayed_refresh_revokes_family` | `test_code_exchange_issues_tokens`, `test_refresh_rotates_and_old_refresh_fails` |
| `mcp/test_auth`: `test_protected_resource_metadata_lists_both_scopes` | `test_protected_resource_metadata_names_issuer` |
| `test_mcp_mount`: `test_initialize_with_allowed_host`, `test_api_health_still_reachable` | every MCP test; `test_health_ok` |
| `test_bulk_rolls`: `test_overdrawn_spool_exposures_floor_at_zero`, `test_unpriced_spool_allowed_and_priced_spool_costs_per_36` | the same sums in `test_bulk_maths` |
| `test_bulk_maths::test_unpriced_spool_has_no_cost` | `test_bulk_1_from_the_sheet` |
| `test_non_negative`: `test_roll_uses_up_the_last_roll_then_fails`, `test_flag_off_roll_ignores_stock` | `test_message_says_how_many_are_held`, `test_rolls_with_flag_off_do_not_reduce_stock` |
| `test_non_negative::test_writers_on_different_pairs_do_not_block_each_other` | nothing, but it would also pass if they did block each other |
| `test_stats`: `test_low_stock_endpoint`, `test_stats_aggregates_use_one_statement` | `test_low_stock_endpoint_shape`; the second counts SQLAlchemy calls, not behaviour |
| `test_tokens`: `test_bearer_post_needs_no_csrf`, `test_session_has_all_scopes` | `test_write_scope_implies_read`; every signed-in test |
| `test_login::test_post_with_csrf_header_succeeds` | `test_logout_invalidates_session` |
| `test_python_version` | nothing to check once Python is gone |

**Fix (1).** `test_rolls_of_other_film_or_format_do_not_affect_stock` never checks its claim: its 120 roll is refused with a 409 because no 120 is in stock, and the test ignores that. Stock some 120 first and assert the roll was saved.

**Merge when written in Rust (about 200 cases into about 25).** The same checks, without rebuilding the database for each value:

- Sign-in and scope tests repeated in nine files (15) become one test that walks every route, which also covers routes that have none today.
- "Who changed it" (5), MCP result equals REST result (13), and "a read token cannot use this write tool" (14) become one table-driven test each.
- Bad-input lists (73 cases in 12 tests) become 12 tests that loop over their values.
- CSV export per table (35), reference data per kind (18) and database constraints (25) become 8 tests.

**Speed.** The pure arithmetic tests take 55 seconds because a shared fixture signs in and stocks the freezer before each one. In Rust they need no database.

**Migration tests (5)** are replaced by: baseline equals the Python schema, an existing `0014` database is adopted untouched, any other revision is refused, and every later migration goes down and up again.

The result is about 480 cases instead of 813, of which the 40 deploy script tests stay in Python. The clean-up step makes 28 of the cuts and the fix in the Python suite (`test_python_version` still guards the image until Python goes, so it leaves with it); the merging happens only in Rust, since the Python versions are about to go. The frontend's 266 tests are not part of this.

## Risks

| Risk | What limits it |
|---|---|
| A subtle behaviour change | The existing tests run against Rust before the switch |
| The MCP library behaves differently with Claude | Built and tried first, with Claude Code against a scratch server |
| The first Rust deploy fails | The rehearsal, the script released first, the pre-deploy backup, an unchanged schema |
| Rust builds starve the NUC, which is also the development machine | CI builds the image; local builds limit parallel jobs |
| Features needed during the port | Hold backend features until the switch, or accept porting them twice |

## Left to the builder

Module boundaries below the layout above, helper crates, log format, and how the test database template is shared.
