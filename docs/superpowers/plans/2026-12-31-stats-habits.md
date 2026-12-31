# The last shadcn/ui pieces, and stats about how you shoot: plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** questions, loading and the More menu use shadcn/ui, and Stats shows lenses, pushing, the mix by month and how long the stock lasts.

**Architecture:** Two pull requests, the second stacked on the first. Tasks 1 to 3 are frontend only. Tasks 4 and 5 add figures to `services/stats.rs`, given to both REST and MCP; tasks 6 and 7 show them.

**Tech Stack:** Base UI 1, shadcn (`base-nova`), Recharts 3, React 19, Vitest 5; Axum, SQLx, Postgres 16.

**Spec:** `docs/superpowers/specs/2026-12-31-stats-habits-design.md`

## Global Constraints

- Node 22. No new npm package or crate. No migration.
- Controls at least 44px tall, fields 16px text. No colour outside `filmboxes/`; no `<style>` tag.
- The server works out every figure. Every new figure is in REST and in MCP.
- After changing SQL: `cargo sqlx prepare -- --all-targets`, committed. `CARGO_BUILD_JOBS=3`.

## Review Focus

- Confirming "Replace the entry" moves the focus to the form, not back to the button (Task 1).
- A month cut short by the period (the first and last of "Last 12 months") links only to its days inside the period (Task 6).
- A roll with two lenses is one roll in every other tally (Task 4).
- A film type in stock that was never developed: no time, not a division by zero (Task 5).
- 1 January: Stats is not empty, and an address with `?period=year` still opens the calendar year (Task 7).

---

### Task 1: Questions

**Files:** create `src/components/ui/alert-dialog.tsx`, `src/components/Confirm.tsx`, `src/components/Confirm.test.tsx`; modify `RollForm.tsx`, `LogRoll.tsx`, `Purchases.tsx`, `DevTimes.tsx`, `Settings.tsx`, `SettingsBulk.tsx` and their tests, and `RecentRolls.test.tsx`.

**Produces:** `Confirm({ title, detail?, action, destructive?, onConfirm, onClose })`; `ConfirmButton({ title, detail?, action?, onConfirm, ...ButtonProps })`, where `action` is the button's own text if left out.

- [x] Tests: the button opens an `alertdialog` named by the question and calls nothing; Cancel and Escape close it and call nothing; the action calls `onConfirm` once and closes it; Cancel has the focus.
- [x] Add the component at our sizes; replace the eight `window.confirm` calls. In the changed tests the person presses the dialog's buttons; every check that was there stays.
- [x] `grep -rn "window.confirm" src` finds nothing. Commit.

### Task 2: Loading

**Files:** create `src/components/ui/skeleton.tsx`, `src/components/Loading.tsx`, `src/components/Loading.test.tsx`; modify every file with `<p>Loading…</p>`.

**Produces:** `Loading({ rows = 3, boxed = false })`: "Loading…" for screen readers, and that many grey rows, with a film box's shape beside each when `boxed`.

- [x] Test: the text is there, the rows are hidden from screen readers, and their number is right.
- [x] Replace each one; `boxed` where the list has film boxes. Commit.

### Task 3: More

**Files:** modify `src/components/AppShell.tsx`, `AppShell.test.tsx`, `src/styles/global.css`; delete `src/components/NavIcon.tsx`.

- [x] Change the More test: it opens a dialog named "More" with the six sections and Sign out; Escape, a tap outside and choosing a section close it; the focus stays inside.
- [x] Render the sections in `Sheet` when open, and in the rail on wide screens only. Remove `.nav-scrim` and the phone's `.nav-rest` rules. Icons from `lucide-react`.
- [x] Look at it in a browser at 390 and 1280px under the real policy. Update `CLAUDE.md`. Full checks. Commit, pull request.

### Task 4: Lenses, pushing and the mix by month (server)

**Files:** modify `backend/src/services/stats.rs`, `backend/tests/api/stats.rs`, `backend/src/mcp/read.rs`, `backend/tests/api/tools.json`, `.sqlx/`.

**Produces:** in every `breakdowns`: `lens` (ids and names) and `exposure` (`pushed`, `box`, `pulled`, no id). In `PeriodStats`: `off_box: [{ film_id, name, ei, stops, count }]`, most rolls first. In each of `PeriodStats.points`: `formats` and `types`, as `[{ id, name, count }]`.

- [x] Tests: two lenses on one roll count for each and the camera counts one; a roll without a lens is in no lens count; EI 1600 on a 400 film is `pushed`, `+2`, and 200 is `pulled`, `-1`; years compare lenses; a month's formats and types add up to its count.
- [x] Let a roll have several of a thing (`Breakdowns<Vec<Item>>`), and work out the stops with `domain::units`. Commit.

### Task 5: Unused lenses and how long the stock lasts (server)

**Files:** as Task 4, and `backend/src/api/stats.rs`, `backend/tests/api/routes.txt`, `backend/tests/api/tools.rs`, `README.md`, the `darkroom-logs-and-stats` and `darkroom-stock` skills, `plugins/darkroom-skills/TESTING.md`.

**Produces:** `GET /api/stats/lens-idle` and `get_lens_idle`: `[{ lens_id, name, last_used }]`. `GET /api/stats/stock-cover` and `get_stock_cover`: `[{ type, rolls, rolls_developed, window_days, days_of_stock }]`, most rolls first; `days_of_stock` is null when nothing was developed.

- [x] Tests: unused lenses first, archived ones and rolls after today left out; 10 rolls at 5 a year last 730 days; a type never developed has null; a type with no stock is left out.
- [x] Add both, with their tools. `cargo sqlx prepare`, format, Clippy, all tests. Commit.

### Task 6: The chart

**Files:** modify `src/components/MonthlyChart.tsx`, `MonthlyChart.test.tsx`.

**Consumes:** Task 4's `points`. **Produces:** `MonthlyChart` takes `splits?: { text: string; parts: { label: string; counts: number[] }[] }[]` and `onMonth?: (index: number) => void`. The page writes the same links out as text.

- [x] Tests: splitting draws one stack per month whose heights add up to the count, and names the parts in the key; "Split by" is not there with the running total; clicking a month opens its link, and one without a link does nothing; the links are there as text with their counts.
- [x] Implement. Commit.

### Task 7: The panels

**Files:** modify `src/api/stats.ts`, `src/pages/stats/{ThisYear,PastYears,shared}.tsx` and tests, `src/test/stats.ts`, `src/styles/global.css`, `CLAUDE.md`.

- [x] Tests: the lens list and unused lenses; "Pushed 12 · Box speed 47 · Pulled 1" and "Ilford HP5 at 1600, +2"; "about 21 months" for 637 days and "about 7 years" for 2555; no time for a null; the period opens on the last 12 months in March and the calendar year in April; `?period=year` holds in January; lenses and pushing on Past years; each new panel offers a retry.
- [x] Implement. Browser check at 390 and 1280px under the real policy. Full checks. Commit, pull request.
