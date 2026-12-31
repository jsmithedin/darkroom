# Darkroom

Self-hosted film photography tracker (replaces a Google Sheet). One Rust program (Axum + SQLx + Postgres) serves the REST API, an authenticated MCP server at `/mcp` and the React PWA. Single user.

- Design: `docs/superpowers/specs/2026-11-22-darkroom-design.md` (decisions, data model, auth) and `docs/superpowers/specs/2026-12-31-rust-backend-design.md` (the move from Python; older plans and designs describe the Python app)
- Findings from spikes and checks: `docs/notes/`

## Commands

```
docker run -d --name darkroom-test-pg -e POSTGRES_USER=darkroom -e POSTGRES_PASSWORD=darkroom \
  -p 127.0.0.1:55432:5432 --tmpfs /var/lib/postgresql/data postgres:16   # what the tests use

cargo nextest run                                # tests (TEST_DATABASE_URL for another Postgres)
cargo fmt && cargo clippy --all-targets -- -D warnings
cargo llvm-cov nextest                           # coverage; CI's floor is 95%
cargo deny check                                 # licences, sources, advisories
cargo run -- serve                               # reads .env; also: migrate [--to N], healthcheck
uvx ruff check . && uvx pytest                   # the deploy script and scripts/, the only Python left
```

**After changing SQL** in a `sqlx::query!`, or a migration, refresh the data that builds use when there is no database, and commit it:

```
export DATABASE_URL=postgresql://darkroom:darkroom@127.0.0.1:55432/dev_schema   # made if it is not there
cargo sqlx database setup --source backend/migrations && cargo sqlx prepare -- --all-targets
```

The live app runs on the development machine, so keep local builds modest (`CARGO_BUILD_JOBS=3`).

## Backend

One crate: a library and a thin `main.rs`. Read the comment at the top of a module first; it states that module's rules.

- `services/` owns every rule and every query. `api/` (REST) and `mcp/` (tools) only translate. `domain/` is pure: input types, stops, bulk film sums. `auth/` works out who is calling.
- **Lints are strict** (`Cargo.toml`): Clippy pedantic, no `unsafe`, and no `unwrap`, `expect`, `panic!` or indexing outside tests. Return an `AppError` (`error.rs`); its message is what people and Claude read, and `Internal` hides the cause from the caller and logs it.
- **A new route** goes in `api/<area>.rs` through `route::Api`, which also takes notes for the API docs from the handler's own types. The handler takes `Reader`, `Writer` or `BrowserSession` (`auth/caller.rs`), which checks the scope and, for the session cookie, the Origin and `X-CSRF-Token`. Add the route to `backend/tests/api/routes.txt` by hand with the scope it should need: one test walks that list and tries every kind of caller.
- **REST `DELETE` takes `BrowserSession`**, so a token cannot delete, and there are **no delete tools** in MCP. A REST write made with a token ends with `audit::rest_write` so it shows on the Activity page; tools do this by themselves.
- **Input types check themselves** (`domain/input.rs`: `Int<1, 200>`, `Exact<7, 2>`, `Text<500>`, `Name<200>`, `Flag`, `Day`), and unknown fields are refused. Never take a `NaiveDate` as input: it reads `05-01-26` as a day in the year 5. Numbers may arrive as text, because AI clients send that. In a PATCH, `Patch<T>` tells "left out" from `null`; a field that cannot be empty uses `not_null`. Rules about several fields go in `Check`.
- **Compare names with `$1::citext`** and pass the value as `name as _`, or the comparison is case-sensitive.
- `spa.rs` answers everything the API does not: files from `FRONTEND_DIST`, else `index.html`. `/assets/*` is kept for a year (Vite hashes the names), the rest is revalidated with a tag made from the content. `/api`, `/oauth`, `/mcp` and `/.well-known` never fall back to the page. See `docs/notes/frontend-serving-and-native-client.md`.
- `security.rs` adds the headers to every response that did not set its own. **Inline scripts and styles and anything from another site are blocked**; the sign-in error page, the consent page and the API docs carry their own policy. The docs load Swagger UI and Redoc at pinned versions with checksums (`api/docs.rs`): change both together.
- `server.rs` gives each request an id, which is in its log lines and in the answer's `x-request-id`. Never log a query string: it can hold a sign-in code.
- `config.rs` refuses to start over https with an empty or placeholder `SESSION_SECRET`.

### Database

- Migrations are `backend/migrations/NNNN_name.up.sql` with a `.down.sql`, and run at start-up. **Every one needs a working undo**: the deploy script uses it to roll back, and a test undoes and redoes them all. `0014_baseline.sql` is where the Python app left off and cannot be undone.
- `alembic_version` stays in the live database until the last Python release no longer matters; a database still at an older Alembic revision is refused at start-up.
- The database repeats the most important rules as CHECK constraints. `backend/tests/api/schema.rs` breaks each one, so a new constraint needs a line there.
- Formats (35mm, 120, 110) and the one `settings` row are part of the schema.

### Rules that are easy to break

- **Any write that can lower stock** follows one order in one transaction: the `loaded_rolls` row first (`FOR UPDATE`), then `lock_pairs` (an advisory lock per film and format, sorted), then write, then `assert_non_negative`, then commit. A shortage is a 409 with `code: insufficient_stock`, which the app turns into the offer of a recount. Only what can lower stock is checked, so a purchase can always repair a shortage.
- **Lock first, read related rows in a second query.** A subquery in the locking statement sees the rows as they were before the wait.
- Stock is never stored: the `stock_levels` view is movements less counted rolls and loaded rolls. Nor are a roll's year, film speed or stops, or what is left on a spool.
- A bulk load keeps the length it used (`metres_mm`) from the settings of that day; what is left in frames and the cost per cassette follow today's settings.
- A recount stores the difference and the figure counted; a stocktake writes nothing at all if any stock changed since it was reviewed, and the same `batch_id` sent twice is applied once.
- A roll leaves stock when it is loaded into a camera. `loaded_rolls` is separate from `rolls`, so history, statistics and spend never see an undeveloped roll. Developing is `POST /api/rolls` with `loaded_roll_id`, which swaps one for the other. Throwing one away also writes a `given_away` movement.
- Reference items are archived, never deleted. An archived item stays on the rolls that have it but cannot be newly chosen. Gear that is sold, given away or broken is archived with it.
- "Today" comes from the time zone in the settings, not from the server.
- **CSV export lists its tables and columns** (`services/export.rs`): a new one stays private until it is added, and a test asks you to decide. Cells that a spreadsheet would run as a formula get an apostrophe. The files are sent with `private, no-store`, because Cloudflare keeps `.csv` by default.
- Low stock (`stats.rs`): at least 3 rolls developed in 365 days, and no more than 90 days left at that pace.

### Sign-in

- Sessions, tokens and OAuth codes are stored only as SHA-256 hashes. A session lasts 30 days from its last use, 90 at most. `ALLOWED_EMAILS` is applied at start-up and **every credential check must honour `users.is_active`**.
- A bad `Authorization` header never falls back to the cookie.
- Personal access tokens (`drk_`) work on `/api` and `/mcp`. OAuth tokens (`dro_`, an hour; refresh `drr_`, 30 days) are bound to `<base>/mcp` and refused on `/api`. Reusing a replaced refresh token ends the whole connection.
- Google is behind the `OidcProvider` trait and faked in tests (`backend/tests/api/fake_google.rs`). Every failure there becomes the "Try again" page. No setting can point sign-in at another provider.

### MCP

- `mcp/mod.rs` keeps no sessions, so a deploy disconnects nobody; `guard` checks Host, Origin and token. See `docs/notes/rust-mcp.md`.
- **A new tool** is a struct of arguments plus a function, added with `.read(...)` or `.write(...)` (`mcp/tools.rs`), which check the scope and list the write in Activity. The struct's doc comment is what Claude reads about the tool.
- `backend/tests/api/tools.json` is the published list of tools. A test compares it with the server and with the skills in `plugins/`, so a change to a tool shows up in review.
- Numbers in answers are declared with `#[schemars(with = "f64")]` where the type is `Decimal`; leaving it out does not compile.

### Tests

- `backend/tests/api/` is one program that drives the real router. Each test gets its own database, copied from a migrated template, so tests run side by side and clean up nothing. Pure sums are tested beside their code.
- `TestApp` (`support.rs`) signs people in and makes tokens; `Shelf` and `Log` stock some film, cameras and rolls.
- Name a test after the behaviour it protects. Loop over bad values inside one test instead of writing one each. Races are tested with requests that really run at once.

## Frontend

Rules:

- A React + Vite single-page app. No Next.js, no server components.
- Controls come from `src/components/ui` (shadcn/ui on Base UI). Look there, and at the shared pieces built from it (`RefSelect`, `CheckField`, `Sheet`, `ConfirmButton`, `Loading`, `ErrorNote`, `FilterButton`, `Choice`, `TabLinks`), before making anything new. `global.css` is for what is only ours (film boxes, shelves, navigation, page layout), not for controls.
- Add a component with `npx shadcn@latest add <name>`, then fit it to the app: 44px tall (`min-h-touch`), 16px text in fields at every width, our greys. `ui/sizes.test.tsx` fails until that is done. Do not import Radix.
- Ask before deleting, revoking or clearing with `ConfirmButton` (`Confirm` for a question that only comes up sometimes), never `window.confirm`; tests press its buttons with `answer(user, "Delete")`. While something loads show `Loading`, with `boxed` where the rows have film boxes.
- Icons come from `lucide-react`.
- Selects and date fields are the browser's own, so that phones show their pickers. Wrap a control in `Label` to name it.
- Colours come from the theme in `src/styles/theme.css`. No hex values in components, except the drawings in `src/filmboxes`. shadcn's `accent` is the grey under a pointer; a film's colour is `--film`.
- Server state goes through TanStack Query hooks in `src/api`, which call `apiFetch`. No other `fetch`.
- The security policy allows no inline scripts or `<style>` tags. Do not loosen it for a component.
- Before calling anything done: `npm run typecheck`, `npm test` and `npm run build`.

Notes:

- `frontend/`: Vite + React + TS + TanStack Query. **Vite 8 needs Node >= 20.19**; nvm's default here is 20.11, so use `/usr/bin/node` (v26) or `.nvmrc` (22). Commands: `npm run dev|build|typecheck|test` (Vitest + Testing Library, jsdom).
- Frontend auth (Task 1.3): `src/api/client.ts` `apiFetch<T>` is the only way to call the API: it sends the cookie, adds `X-CSRF-Token` on unsafe methods (fetched from `/api/me` and cached) and sends 401s to `/login`. Hooks in `src/api/hooks.ts` (`useMe`, `useTokens`, `useCreateToken`, `useRevokeToken`, `useLogout`). Routes in `src/App.tsx` (react-router); `AppShell` guards everything but `/login`. Tests mock `fetch` with `vi.stubGlobal` and call `setCsrfToken`/`setUnauthorizedHandler` to avoid real redirects. Reference data (Task 2.2): `src/api/reference.ts` (`REF_KINDS`, `useRefItems(kind, {includeArchived})`, create/update/archive hooks; query key `["ref", kind, includeArchived]`), `components/RefSelect.tsx` (**use this for every camera/lens/film/developer/filter/format dropdown**: hides archived items except the selected one), `components/RefList.tsx` (add/edit/archive for one kind), `pages/Reference.tsx` at `/reference/:kind`. Extra fields per kind (camera `fixed_lens`/`notes`, film `type`/`box_iso`) live in `RefForm` inside `RefList.tsx`. Log screen (Task 2.4): `/rolls` is `pages/Rolls.tsx` (searchable history grouped by month, filters in the URL and open when it has some, reuses `RollCard`). `/` is `pages/LogRoll.tsx` = `components/LoadedRolls.tsx` (see Loaded rolls) + `components/RollForm.tsx` (create and edit; all draft values are strings, `draftToBody` converts) + `components/RecentRolls.tsx`. `lib/setup.ts` remembers camera, lenses (`lens_ids`; an old saved `lens_id` still loads), format and developer in localStorage (`darkroom.setup`) and `applyCameraDefaults` fills lenses/format from the camera's last roll; `RollForm`'s `LensPicker` adds a select per lens ("Add another lens"); `lib/stops.ts` mirrors the backend stops maths for the live display ("Pushed 2 stops") (the server value is authoritative). After a create the setup fields and date are kept and film, EI, dev time, subject and notes cleared. An unsaved new roll is kept in localStorage (`darkroom.draft`, `lib/draft.ts`) once it has a film, EI, dev time, filter, subject or notes; a successful create clears it (in `useCreateRoll`, so it works after an unmount) and the form has a Clear button. `src/test/mockApi.ts` is an in-memory fetch mock for screen tests. `RefSelect.onChange(id, item)` also passes the full item (used to read a film's box ISO). Stock screens (Task 3.5): `api/stock.ts` (types and hooks for stock, movements, bulk rolls and settings; **writes invalidate `stock`, `movements` and `bulk`, roll writes also `stock`**; `insufficientStock(error)` reads the 409 body), `components/ErrorNote.tsx` (**use it to show any write error**: a refused stock write also gets "Record a recount" and "Record a purchase" links to `/stock?recount=film:format` and `/purchases?film=..&format=..`), `components/BulkMeter.tsx`, `lib/format.ts` (exact `parsePounds`/`parseMetres` into pence/mm, never floats). Pages: `Stock` (individual rolls as shelves of film boxes by type and format, a tap opens the recount; zero rows hidden by default, film-name search and type filter for rolls and bulk spools, format filter for individual rolls, roll sorting by name or quantity, recount form, spool meters with sorting by remaining length), `Purchases` (Bought / Loaded from bulk / Given away, recent entries with edit and delete, paged by offset and filtered by kind and film), `SettingsBulk` (leader, pitch, timezone, edit and delete spools; **new spools are added from the Purchases screen's "Bulk spool" mode**, using the shared `components/SpoolForm.tsx`, whose `simple` mode hides "used before tracking" and "finished") under `SettingsLayout` tabs at `/settings` and `/settings/bulk`. `ApiError.body` holds the parsed error JSON. Tests render with `renderApp` (`src/test/render.tsx`: query client + MemoryRouter) and the in-memory `installMockApi({ handler })` for routes it does not know. Styles are plain CSS in `src/styles/global.css` (44px touch targets, 16px inputs, dark theme only; `src/styles/touch.test.tsx` checks the 44px and 16px rules against the real stylesheet on every screen in its list; **add a new screen to its `screens` list**).
- Look (film boxes, 2026-12-24; design in `docs/superpowers/specs/2026-12-24-film-boxes-redesign-design.md`): the page is grey and white and **the film boxes carry all the colour**, so do not add an accent colour elsewhere. `src/filmboxes/`: `designs.tsx` holds one drawn SVG box front per film (matched by a forgiving regex on the name, with the film's `accent`), `FilmBox.tsx` has `<FilmBox film={{name, type}} format>` (long box for 120), `filmAccent(name)` and `findDesign(name)`. A film with no drawing gets a plain labelled box tinted by type; to add one, add an entry to `DESIGNS`. **No logo files or product photos: the repo is public.** Boxes are `aria-hidden`, so always put the film's name in real text beside them (tests ignore `svg *` in text queries, set in `src/test/setup.ts`). Layout helpers: `.page-head`, `.wide` (full-width page), `.cards` > `li.boxed` > `.record`, `.form-grid`. `components/Sheet.tsx` is a native `<dialog>` (bottom sheet on phones), `components/FilterButton.tsx` opens a page's hidden filter panel. The font is self-hosted (`@fontsource-variable/archivo`); no remote fonts, inline scripts or `style="..."` in markup strings, so a strict CSP works. Navigation is in `AppShell`: a side rail from 56rem, below that a bottom bar with four sections and More, which opens the rest in a `Sheet`. Pinned on iOS the page runs under the clock and home indicator (`viewport-fit=cover`), so anything fixed to an edge must add `--safe-*`. The icon source is `public/icons/icon.svg`; re-render the PNGs beside it after a change.
- Loaded rolls: `api/loaded.ts` (key `["loaded"]`; loaded writes also invalidate `stock` and `movements`, `useCreateRoll` also `loaded`), `components/LoadedRolls.tsx` (both lists), `components/LoadForm.tsx` (load, edit, remove). Develop passes the roll to `<RollForm start>`; the link is `RollDraft.loaded_roll_id`, kept in the stored draft, and the form offers a matching loaded roll when one is typed in by hand.
- Stocktake: `components/Stocktake.tsx` (count, review differences, apply) opened from the Stock page's "Stocktake…" button. It makes the `batch_id` and sends the stock the person reviewed with each count.
- Inventory: `pages/Inventory.tsx` at `/inventory` (query key `["inventory", status]`; camera and lens writes invalidate it), gear fields in `RefForm`, `lensSpec()` in `api/reference.ts`. Dev times: `api/devtimes.ts`, `pages/DevTimes.tsx`. Low stock: `useLowStock` (key `["stock","low"]`, so stock and roll writes refresh it) and the "Running low" panel at the top of `pages/Stock.tsx`.
- Dashboard, labelled "Stats" in the app (Task 5.3; two tabs since 2026-12-28, design in `docs/superpowers/specs/2026-12-28-stats-tabs-design.md`): `pages/Dashboard.tsx` at `/dashboard` (route **lazy-loaded** so Recharts stays out of the main bundle: this part is 131 kB gzip) is only the tab shell. `pages/stats/ThisYear.tsx` has the headline and chart, running low, stock totals with how long each type lasts (`/api/stats/stock-cover`), films and cameras (linked to History with the period's dates), lenses, what was pushed or pulled, the cameras and lenses unused the longest (`/api/stats/lens-idle`) and the smaller tallies. It opens on the last 12 months from January to March and on the calendar year after that, so tests that depend on it pin the date; `pages/stats/PastYears.tsx` has the year-by-year tables (`CompareTable.tsx`), a line per year, and spend, which is hidden until something has a price. The choices live in the address (`?tab=past`, `?period=last12`, `?count=whole`) through `useAddress`, which drops defaults and ignores unknown values. `components/MonthlyChart.tsx` takes any number of series, newest first: white, then greys, then dashed greys (Recharts through `components/ui/chart.tsx`, with colours straight from the theme; tests draw the real chart at 320 by 200, since jsdom has no layout). `splits` offers "Split by" with the monthly bars: the parts keep a fixed order, so a shade always means the same thing. `onMonth` opens a month: `MonthTargets` lays a clear rectangle over each one, because Recharts' own click does nothing on a first tap, and the bars let taps through (jsdom shows neither, so check taps in a real browser). `ui/chart.tsx` leaves out shadcn's `config`, because it writes a `<style>` tag that the security policy blocks. `components/Breakdown.tsx` draws CSS bars scaled to the largest row, with an optional limit ("Show all") and links; film rows get their box and colour. Each panel shows its own loading and error (with retry).

## Running it

- The image is built on the NUC and published nowhere (decided 2026-12-31, to depend less on GitHub); the deploy script tags each build with its commit (`APP_TAG`, `darkroom-app:<commit>`) so a rollback can start a kept build. **The deploy script must cope with a new kind of image before that image is released**: a running deploy uses the copy it started with. `Dockerfile` builds the frontend, then the program with its crates in a layer of their own, then a slim Debian image that runs `darkroom serve` as uid 1000. It has no `ENTRYPOINT`, because the deploy script runs `darkroom migrate --to N` in it. `ops/image-test.sh` starts an image against a throwaway Postgres.
- `compose.yaml`: `app`, `db` and `backup`, no `ports:`, the database password in `PGPASSWORD` and not in `DATABASE_URL` (a `/` in it would break the URL), and the external network named by `CLOUDFLARED_NETWORK`. Check with `docker compose --env-file .env.example config`.
- Deploys (#39): pull-based, no self-hosted runner. `ops/deploy/deployer.py` (stdlib Python 3.10+, tests in `ops/deploy/tests/`, run with `uvx pytest`) runs from two systemd timers on the NUC (`deploy` and `health`, every 5 minutes). It deploys only the tip of `main` when GitHub shows it verified and `backend`, `frontend`, `image` and `skills` passed on that commit (**if a CI job is renamed or added, update `REQUIRED_CHECKS` and branch protection together**), backs up first, rolls back on an unhealthy start (downgrading the database first if the failed version migrated it, so **every migration needs a working downgrade**), keeps the last three releases' images, and sends Telegram alerts (also when `app` or `db` is down, and when the newest `./backups` dump is over 36 hours old). Setup is in `ops/deploy/README.md`. Do not add `runs-on: self-hosted` to any workflow: the repo is public.
- Backups (Task 7.2): the `backup` compose service (`ops/backup/`, `postgres:16` image so `pg_dump` matches the server) runs `run.sh` (dump at start-up, then daily at `BACKUP_HOUR` UTC), `backup.sh` (dump to a temp file, `pg_restore --list` check, move to `/backups/darkroom-YYYYMMDD.dump` without overwriting, delete dumps older than `RETENTION_DAYS` but always keep the newest 3) and `restore.sh <dump> <db> [--replace]` (restores into a temporary database and only then renames it into place, so a failed restore changes nothing; `--replace` keeps the old database as `<db>_old_<time>`; prints `rolls` and `stock_movements` counts). The service has `init: true` so stop is prompt. `ops/backup/selftest.sh` exercises all of it against a throwaway Postgres and runs in the CI `image` job. `./backups` is gitignored.

## Conventions

- Money is integer pence, lengths integer millimetres. No floats for either.
- No SQLite, ever. Tests use real Postgres.
- No SQL built from strings, except the export's own list of names.
- External URLs come from `PUBLIC_BASE_URL`, never request headers.
- Test first, one commit per task.

## Workflow (GitHub issues and PRs)

- Every planned task is a GitHub issue (`gh issue list`, `gh issue view N`). Work from the issue: follow its steps in order.
- One branch and one PR per task (or per tightly related group), branched from an up-to-date `main`. Never push to `main` directly. **Merging to `main` deploys to the live app.**
- Keep issues current as you go: tick completed steps in the issue body, comment on findings, deviations from the plan, or blockers, and comment with the commit/PR when done.
- PR body links the issue with `Closes #N` (use `Refs #N` if a manual step remains, and leave the issue open until it is verified). Issues close when the PR merges.
- If the work changes how things run or are laid out, update this file, the README and `docs/notes/` in the same PR.
- Run the checks under Commands (plus `npm run typecheck` and `npm test` for frontend work) before opening the PR.
- CI (`.github/workflows/ci.yml`) runs four jobs on every PR and push to `main`: `backend` (format, Clippy, tests with a 95% coverage floor, SQLx query data, licences and sources), `frontend` (typecheck, tests with coverage floors, build), `image` (builds it, starts it against Postgres, tests backup and restore, compose has no `ports:`) and `skills` (skill files valid and in sync, zips build, the deploy script's tests). `advisories.yml` checks the crates for known problems weekly, and on PRs that change them. The repo is public and `main` is protected: PRs only, the four checks must pass, no force push, admins included (settings and reasoning in `docs/notes/repo-protection-and-testing.md`). Never approve a fork PR's workflows without reading them. Any deploy workflow must itself wait for CI.
