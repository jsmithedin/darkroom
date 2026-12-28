# Loaded Cameras Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Record a roll when it goes into a camera, taking it out of stock then, and turn it into a normal log entry at development.

**Architecture:** A new `loaded_rolls` table holds rolls in cameras and rolls waiting to be developed, and the `stock_levels` view subtracts them. `create_roll` accepts a `loaded_roll_id` and swaps the loaded record for a roll in one transaction. REST, MCP and the Log page are thin layers over `services/loaded.py`.

**Tech Stack:** FastAPI, SQLAlchemy 2 async, Alembic, Postgres 16, React, TanStack Query, Vitest. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-28-loaded-cameras-design.md`

## Global Constraints

- Branch `task-150-loaded-cameras`. Never push to `main`.
- Tests use real Postgres (Docker must be running). Frontend commands need Node >= 20.19: use `/usr/bin/node`.
- Stock writes follow lock, write, flush, assert, commit. Where a `loaded_rolls` row is involved, lock that row (`with_for_update`) **before** `lock_pairs`, in every path, so writers cannot deadlock.
- Write routes end with `audit_rest_write`; DELETE routes take `require_session_principal`; no MCP delete tools.
- Every migration needs a working downgrade.
- No accent colours, `style="..."` strings or remote assets. Touch targets 44px, inputs 16px. The film's name is always in text beside its box.
- Commit messages end with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.

## Review Focus

1. Develop saved twice (double tap, or the app and Claude together): one roll, stock down by one in total, the second save refused. (Task 2)
2. The camera or film was archived or sold while the roll was loaded: it can still be developed. (Task 2)
3. The film was recorded wrongly at loading and corrected on the log form: the wrong film goes back, the right one is used, and it is refused if there is none. (Task 2)
4. A new roll loaded with a date earlier than the old roll's loading date: the old roll still finishes cleanly, not a server error. (Task 1)
5. The app is reloaded half way through developing: the saved draft still knows which loaded roll it came from. (Task 5)

## Files

| File | Responsibility |
|---|---|
| `backend/app/models/loaded.py` (new) | `LoadedRoll` |
| `backend/alembic/versions/0014_loaded_rolls.py` (new) | table, `rolls.loaded_on`, view |
| `backend/app/schemas/loaded.py` (new) | `LoadedRollIn/Update/Out` |
| `backend/app/services/loaded.py` (new) | load, list, change, remove, find match |
| `backend/app/api/loaded.py` (new) | `/api/loaded-rolls` |
| `backend/app/services/rolls.py`, `schemas/rolls.py`, `api/rolls.py` | developing a loaded roll |
| `backend/app/mcp/read_tools.py`, `write_tools.py` | three new tools, `log_roll` guard |
| `frontend/src/api/loaded.ts` (new) | types and hooks |
| `frontend/src/components/LoadForm.tsx` (new) | load and edit form, remove choices |
| `frontend/src/components/LoadedRolls.tsx` (new) | the two lists |
| `frontend/src/components/RollForm.tsx`, `pages/LogRoll.tsx`, `lib/draft.ts`, `api/rolls.ts` | developing from the form |

---

### Task 1: Loaded rolls in the database, service and API

**Files:**
- Create: `backend/app/models/loaded.py`, `backend/alembic/versions/0014_loaded_rolls.py`, `backend/app/schemas/loaded.py`, `backend/app/services/loaded.py`, `backend/app/api/loaded.py`, `backend/tests/loaded/__init__.py`, `backend/tests/loaded/test_loaded_rolls.py`
- Modify: `models/__init__.py`, `models/rolls.py`, `models/stock.py` (`STOCK_LEVELS_SQL`), `services/rolls.py`, `services/export.py`, `main.py`
- Test: also `backend/tests/test_migrations.py`, `backend/tests/test_token_writes.py`

**Interfaces:**
- Consumes: `lock_pairs`, `assert_non_negative`, `Pair` (`services/stock.py`); `NotFoundError`, `InvalidReferenceError` (`services/rolls.py`).
- Produces:
  - Model `LoadedRoll(AuditMixin, Base)`: `camera_id`, `film_id`, `format_id` (FK, RESTRICT), `ei Numeric(7,2)`, `loaded_on: date`, `finished_on: date | None`, `source` (default `factory`), `counts_against_stock` (default true), `notes: str | None`; joined relationships `camera`, `film`, `format`; indexes on `camera_id` and `(film_id, format_id)`; checks `ei_positive`, `source`, `finished_after_loaded` (`finished_on IS NULL OR finished_on >= loaded_on`).
  - `Roll.loaded_on: Mapped[date | None]`.
  - `LoadedRollIn`: `camera_id, film_id, format_id, ei: Ei, loaded_on, source="factory", counts_against_stock=True, notes: Text | None = None, keep_current: bool = False`. `LoadedRollUpdate`: the same fields plus `finished_on`, without `keep_current`, all optional; only `notes` and `finished_on` accept null. `LoadedRollOut`: `id, camera: RefOut, film: FilmRefOut, format: RefOut, ei: Number, loaded_on, finished_on, source, counts_against_stock, notes` and computed `stops_vs_box`.
  - `services/loaded.py`:
    - `class InvalidLoadedRollError(Exception)`
    - `list_loaded(db) -> list[LoadedRoll]`: in cameras first by camera name then `loaded_on`; then waiting by `finished_on`, `created_at`.
    - `load_camera(db, actor, data: LoadedRollIn) -> LoadedRoll`
    - `update_loaded(db, actor, loaded_id, data: LoadedRollUpdate) -> LoadedRoll`
    - `remove_loaded(db, actor, loaded_id, outcome: Literal["restock", "wasted"], today: date) -> None`
  - `services/rolls.py`: `_check_refs` renamed `check_refs(db, data, current: Roll | LoadedRoll | None)`.

- [ ] **Step 1: Write the failing tests** in `backend/tests/loaded/test_loaded_rolls.py`. Reuse `purchase` and `stock_of` from `tests.stock.test_non_negative`. Helper:

```python
def load_body(g: dict[str, str], **over: Any) -> dict[str, Any]:
    return {
        "camera_id": g["camera"],
        "film_id": g["film"],
        "format_id": g["format35"],
        "ei": 1600,
        "loaded_on": "2026-12-12",
    } | over
```

| Test | Asserts |
|---|---|
| `test_loading_takes_one_roll_from_stock` | purchase 2; POST gives 201 with `finished_on` null, `stops_vs_box == "+2"`; stock 1; `/api/rolls` total 0 |
| `test_loading_without_stock_is_refused` | 409, `code == "insufficient_stock"`; list is `[]` |
| `test_film_already_loaded_leaves_stock_alone` | purchase 1; `counts_against_stock: False`; stock 1 |
| `test_loading_again_finishes_the_previous_roll` | load on 12th, then 20th in the same camera; the first has `finished_on == "2026-12-20"`; a roll in `camera2` keeps null |
| `test_keep_current_leaves_both_in_use` | second load with `keep_current: True`; both `finished_on` null |
| `test_backdated_load_finishes_previous_on_its_own_loading_date` | first loaded 12th, second 1st; 201 and the first has `finished_on == "2026-12-12"` |
| `test_finish_and_put_back` | PATCH `finished_on` to a date, then null; both 200; stock unchanged |
| `test_finished_before_loaded_422` | PATCH `finished_on: "2026-12-01"`; 422, detail "A roll cannot be finished before it was loaded." |
| `test_changing_the_film_moves_stock` | purchase 1 of each film; PATCH `film_id` to film2; Tri-X 1, Portra 0 |
| `test_changing_to_a_film_not_held_is_refused` | 409; the record still has the first film |
| `test_remove_back_to_stock` | DELETE `?outcome=restock` gives 204; stock back; list empty |
| `test_remove_as_wasted` | DELETE `?outcome=wasted`; stock still down one; newest movement is `given_away`, `rolls == -1`, `notes == "Wasted in Nikon FM2"` |
| `test_wasted_uncounted_roll_records_no_movement` | loaded with the flag off; no movements, stock unchanged |
| `test_remove_needs_an_outcome` | DELETE without it gives 422 |
| `test_archived_camera_422` | archive the camera, then load it; 422 "The camera 'Nikon FM2' is archived." |
| `test_two_loads_of_the_last_roll` | purchase 1; `asyncio.gather` two loads into different cameras; statuses sorted `[201, 409]`; stock 0 |
| `test_list_order` | in cameras by name, then waiting |

- [ ] **Step 2:** In `test_migrations.py` add `test_0014_downgrade_restores_the_stock_view`: insert a loaded roll by SQL, downgrade to `0013`, check that `stock_levels` can be selected and `loaded_rolls` is gone, then upgrade to head in a `finally`. In `test_token_writes.py`, extend `every_write` with one load and one PATCH, add `"load_camera"` and `"update_loaded_roll"` to `EXPECTED`, and add the loaded roll's URL with `?outcome=restock` to the returned delete URLs.

- [ ] **Step 3:** Run `uv run pytest backend/tests/loaded backend/tests/test_migrations.py backend/tests/test_token_writes.py`. Expected: the new tests fail with 404s and missing tables.

- [ ] **Step 4: Model and migration.** `0014` creates the table, adds `rolls.loaded_on`, and replaces the view with one more branch, matched in `STOCK_LEVELS_SQL`:

```sql
UNION ALL
SELECT film_id, format_id, -1 FROM loaded_rolls WHERE counts_against_stock
```

The downgrade drops the view, recreates the 0006 version, then drops the column and the table.

- [ ] **Step 5: Schemas and service.** Points the tests do not settle:
  - `load_camera` selects the camera's rolls with `finished_on IS NULL` `with_for_update`, ordered by id, before locking stock. Unless `keep_current`, each gets `finished_on = max(its loaded_on, data.loaded_on)`.
  - `update_loaded` mirrors `update_roll`: lock old and new pairs, assert only the new pair and only when it now counts and did not before.
  - `remove_loaded` with `wasted` deletes the row and, if it counted, adds the `given_away` movement dated `today` in the same commit.

- [ ] **Step 6: Routes** in `api/loaded.py`, registered in `main.py` after `rolls_api`: `GET /api/loaded-rolls` (plain list), `POST` (201, audit `load_camera`), `PATCH /{loaded_id}` (audit `update_loaded_roll`), `DELETE /{loaded_id}?outcome=` (204, browser only; `today` from `london_today` and the timezone setting, as `api/stats.py` does). Entity type `loaded_roll`. `NotFoundError` is 404; `InvalidReferenceError` and `InvalidLoadedRollError` are 422. Add `"loaded_rolls"` to `EXPORT_TABLES` after `"lenses"`.

- [ ] **Step 7:** Run `uv run pytest`, `uv run ruff check . && uv run ruff format --check .`, `uv run mypy backend/app`. Expected: all pass, including `test_models_match_migrations`.

- [ ] **Step 8: Commit** `feat: record film loaded in a camera`

---

### Task 2: Develop a loaded roll

**Files:**
- Modify: `backend/app/schemas/rolls.py`, `backend/app/services/rolls.py`, `backend/app/api/rolls.py`
- Test: `backend/tests/loaded/test_develop.py`

**Interfaces:**
- Consumes: `LoadedRoll`, `check_refs`, `load_body` from Task 1.
- Produces: `RollIn.loaded_roll_id: uuid.UUID | None = None` (not on `RollUpdate`); `RollOut.loaded_on: date | None`; `create_roll` raises `NotFoundError("That roll is no longer loaded or waiting. It may already have been logged.")`, which `POST /api/rolls` returns as 404.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_developing_does_not_take_a_second_roll` | purchase 1, load, POST `/api/rolls` with `loaded_roll_id`: 201; stock 0; loaded list empty; roll `loaded_on == "2026-12-12"`, `counts_against_stock` true |
| `test_developing_a_waiting_roll` | the same after PATCH `finished_on` |
| `test_uncounted_loaded_roll_stays_uncounted` | loaded with the flag off, body sends `counts_against_stock: True`; the roll has false; stock unchanged |
| `test_correcting_the_film_moves_stock` | loaded as Tri-X, developed as Portra, one of each bought; Tri-X 1, Portra 0 |
| `test_correcting_to_a_film_not_held_is_refused` | 409; the loaded roll is still listed; no roll logged |
| `test_developing_twice_at_once_logs_one_roll` | `asyncio.gather` two POSTs; statuses sorted `[201, 404]`; rolls total 1; stock down one |
| `test_camera_archived_while_loaded_can_still_be_developed` | archive the camera and film after loading; 201 |
| `test_a_different_archived_camera_is_still_refused` | loaded in `camera`, body names an archived `camera2`; 422 |
| `test_unknown_loaded_roll_404` | the exact message above |
| `test_deleting_the_developed_roll_returns_it_to_stock` | DELETE the roll; stock back to 1 |

- [ ] **Step 2:** Run `uv run pytest backend/tests/loaded/test_develop.py`. Expected: FAIL, 422 for the unknown field.

- [ ] **Step 3: Implement in `create_roll`.** With a `loaded_roll_id`: select that row `with_for_update` (missing raises), pass it to `check_refs` as `current`, take `loaded_on` and `counts_against_stock` from it, lock both pairs, delete the row and add the roll, flush, then assert the new pair only if the roll counts and its pair differs from the loaded one. Without it, behaviour is unchanged.

- [ ] **Step 4:** Run `uv run pytest`, ruff and mypy as in Task 1. Expected: all pass.

- [ ] **Step 5: Commit** `feat: develop a loaded roll without using stock twice`

---

### Task 3: Claude tools and skill

**Files:**
- Modify: `backend/app/mcp/read_tools.py`, `backend/app/mcp/write_tools.py`, `backend/app/services/loaded.py`, `plugins/darkroom-skills/skills/darkroom-log-roll/SKILL.md`, `.../darkroom-purchase/SKILL.md`, `.../darkroom-stock/SKILL.md`, `plugins/darkroom-skills/TESTING.md`, `plugins/darkroom-skills/.claude-plugin/plugin.json` (version 0.6.0), `README.md` (tool list and the `darkroom-log-roll` line)
- Test: `backend/tests/mcp/test_read_tools.py`, `backend/tests/mcp/test_write_tools.py`

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces:
  - `services/loaded.py`: `find_match(db, camera_id, film_id, format_id) -> LoadedRoll | None`, waiting rolls before those in the camera, oldest first.
  - `list_loaded_rolls() -> list[LoadedRollOut]`
  - `load_camera(camera, film, ei, loaded_on, format="35mm", source="factory", counts_against_stock=True, keep_current=False, notes=None) -> LoadedRollOut`
  - `update_loaded_roll(loaded_roll_id, camera=None, film=None, format=None, ei=None, loaded_on=None, finished_on=None, source=None, counts_against_stock=None, notes=None, clear: list[Literal["finished_on", "notes"]] | None = None) -> LoadedRollOut`
  - `log_roll(..., loaded_roll: str | None = None)`: a loaded roll's id, or `"none"`. Its `source` becomes `Literal["factory", "bulk"] | None = None`: when omitted, `source` and `notes` come from the loaded roll, or are `"factory"` and null without one.

- [ ] **Step 1: Write the failing tests.** Add the three tools to `READ_TOOLS` / `WRITE_TOOLS` with minimal valid arguments, plus:

| Test | Asserts |
|---|---|
| `test_list_loaded_rolls_matches_rest` | same as `GET /api/loaded-rolls` |
| `test_load_then_log_uses_one_roll` | `load_camera`, then `log_roll` with its id; `get_stock` down one in total; both audited |
| `test_log_roll_asks_when_a_loaded_roll_matches` | `log_roll` without `loaded_roll` is an error naming the camera, loading date and id; nothing logged |
| `test_log_roll_none_logs_a_different_roll` | `loaded_roll="none"` logs it; the loaded roll remains |
| `test_logging_keeps_the_loaded_rolls_source_and_notes` | loaded as bulk with notes "expired 2019"; `log_roll` with only its id has both; passing `notes` replaces them |
| `test_finish_and_put_back_with_clear` | `finished_on` set, then `clear=["finished_on"]` |

Error text: `"This looks like the {film} loaded in the {camera} on {loaded_on} (id {id}). Pass loaded_roll with that id, or loaded_roll='none' if it is a different roll."`

- [ ] **Step 2:** Run `uv run pytest backend/tests/mcp`. Expected: the new tests fail on unknown tools.

- [ ] **Step 3: Implement the tools** in the style of `log_roll` and `update_roll`. Add `loaded_svc.InvalidLoadedRollError` to `REFUSALS`. `load_camera`'s description says it takes a roll from stock, finishes the camera's previous roll unless `keep_current`, and is **not** for winding cassettes from bulk (`record_bulk_load`). `get_stock`'s description adds that rolls in cameras are not counted.

- [ ] **Step 4: Update the skills.**
  - `darkroom-log-roll`: list the three tools; add "I put HP5 in the Contax" and "what's in my cameras?" to the description; check `list_loaded_rolls` before logging; when a camera is loaded again, say that the previous roll was marked finished. Removing a loaded roll is done in the app.
  - `darkroom-purchase`: "loaded cassettes from a spool" is this skill; "loaded film into a camera" is `darkroom-log-roll`.
  - `darkroom-stock`: stock excludes rolls in cameras; use `list_loaded_rolls` for those.
  - `TESTING.md`: a row each for loading, listing, finishing, and logging a loaded roll.

- [ ] **Step 5:** Run `uv run pytest`, ruff and mypy. Expected: all pass, including `test_skills.py`.

- [ ] **Step 6: Commit** `feat: load cameras and see what is loaded from Claude`

---

### Task 4: Load a camera on the Log page

**Files:**
- Create: `frontend/src/api/loaded.ts`, `frontend/src/components/LoadForm.tsx`, `frontend/src/components/LoadedRolls.tsx`, `frontend/src/components/LoadedRolls.test.tsx`
- Modify: `frontend/src/pages/LogRoll.tsx`, `frontend/src/test/mockApi.ts` (`GET /api/loaded-rolls` returns `api.loaded`, default `[]`), `frontend/src/styles/global.css`, `frontend/src/styles/touch.test.tsx`

**Interfaces:**
- Consumes: Task 1 endpoints; `Sheet`, `RefSelect`, `ErrorNote`, `FilmBox`, `formatDay`, `todayLocal`, `fetchLastRoll`, `useStock`.
- Produces:
  - `interface LoadedRoll { id; camera: Ref; film: Ref & { type: FilmType; box_iso: number }; format: Ref; ei: number; loaded_on: string; finished_on: string | null; source: "factory" | "bulk"; counts_against_stock: boolean; notes: string | null; stops_vs_box: string }`
  - `useLoadedRolls()` (key `["loaded"]`), `useLoadCamera()`, `useUpdateLoaded(id)`, `useRemoveLoaded()` (takes `{ id, outcome }`). Writes invalidate `loaded`, `stock` and `movements`.
  - `<LoadForm loaded?={LoadedRoll} onDone={() => void} />`, `<LoadedRolls onDevelop={(r: LoadedRoll) => void} />`

- [ ] **Step 1: Write the failing tests** in `LoadedRolls.test.tsx`:

| Test | Asserts |
|---|---|
| `lists rolls in cameras and waiting separately` | headings "In cameras" and "Waiting to be developed"; each row has the film's name, camera, "EI 1600" and date; only the first list has Finished |
| `says so when nothing is loaded` | "No film loaded." and the "Load a camera" button; no waiting heading |
| `loads a camera` | picking the camera fills the format from its last roll, picking Tri-X sets EI 400; submit posts `{camera_id, film_id, format_id, ei: 400, loaded_on: today, source: "factory", counts_against_stock: true, keep_current: false, notes: null}`; the sheet closes |
| `offers to keep the roll already in the camera` | box "Keep the Pan F in use too (it's in another back)" appears only for a camera with a roll in it, unticked; ticking posts `keep_current: true` |
| `film already loaded can skip stock` | unticking "Take from stock" posts false |
| `a refused load offers a purchase` | 409 body shows "Record a purchase"; the sheet stays open |
| `finishes a roll` | Finished patches `{finished_on: today}` |
| `edits a roll and puts it back in the camera` | a waiting roll's Edit has "Put back in the camera", which patches `finished_on: null` |
| `removing asks where the film went` | Edit, Remove, then "Put back in stock" and "Wasted" call DELETE with `outcome=restock` / `outcome=wasted`; Cancel calls nothing |

- [ ] **Step 2:** Run `cd frontend && npm test -- LoadedRolls`. Expected: FAIL, modules missing.

- [ ] **Step 3: Implement.** `LoadForm` opens in a `Sheet` labelled "Load a camera" or "Edit loaded roll". Fields in order: Camera, Film (with stock counts for the format, as in `RollForm`), EI, Format, Loaded on, Source, Notes, Take from stock. For a roll that did not count, the date line reads "Loaded 12 December, not from stock". `LogRoll` renders `<LoadedRolls>` above the notebook; `onDevelop` is wired in Task 5. Use `.cards`, `.boxed` and `.record`.

- [ ] **Step 4:** In `touch.test.tsx`, give the Log screen one loaded roll, and add a screen for the open load form.

- [ ] **Step 5:** Run `npm test` and `npm run typecheck`. Expected: all pass.

- [ ] **Step 6: Commit** `feat(ui): load a camera from the log page`

---

### Task 5: Develop from the Log page, and docs

**Files:**
- Modify: `frontend/src/api/rolls.ts`, `frontend/src/components/RollForm.tsx`, `frontend/src/pages/LogRoll.tsx`, `CLAUDE.md`, `docs/backlog.md`, `docs/superpowers/specs/2026-11-22-darkroom-design.md`
- Test: `frontend/src/components/RollForm.test.tsx`, `frontend/src/pages/LogRoll.test.tsx` (new)

**Interfaces:**
- Consumes: `LoadedRoll`, `useLoadedRolls`, `<LoadedRolls onDevelop>`.
- Produces: `RollDraft.loaded_roll_id: string` (`""` when none; `rollToDraft` gives `""`); `loadedToDraft(blank: RollDraft, r: LoadedRoll): RollDraft` in `api/rolls.ts`; `<RollForm start?={LoadedRoll}>`. Only `useCreateRoll` sends `loaded_roll_id`, as `d.loaded_roll_id || null`, and it also invalidates `loaded`.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `Develop fills the log form` (LogRoll) | camera, film, format, EI, source and notes from the loaded roll; lens from the camera's last roll; "Developed on" today; the form has focus |
| `saving sends the loaded roll and clears the link` | POST has `loaded_roll_id`; after saving, a second roll posts null |
| `developing hides the stock box` | no "Counts against stock"; text "Already taken from stock when it was loaded." or, for an uncounted roll, "Not taken from stock." |
| `keeps the loaded roll across a remount` | unmount and render again; saving still posts the id |
| `asks before replacing a half-typed entry` | with a draft, Develop calls `confirm("Replace the entry you have started?")`; refusing leaves the draft |
| `Clear lets go of the loaded roll` | after Clear, the stock box is back |
| `offers the matching loaded roll` | choosing its camera, film and format by hand shows "This looks like the Tri-X loaded in the Nikon FM2 on 12 December." with "Use that roll"; tapping it links the draft and keeps what was typed |
| `a roll logged elsewhere shows the reason` | a 404 shows the server's message and the entry stays |
| `editing a logged roll never sends loaded_roll_id` | PATCH body has no such key |

- [ ] **Step 2:** Run `npm test -- RollForm LogRoll`. Expected: the new tests fail.

- [ ] **Step 3: Implement.** `LogRoll` keeps the chosen `LoadedRoll` in state and gives `RollForm` a `key` that changes on each Develop. With `start`, `RollForm` ignores the stored draft, applies `loadedToDraft`, fetches the last roll for lenses only, then scrolls to and focuses the form heading. `outOfStock` is false while linked.

- [ ] **Step 4:** Run `npm test`, `npm run typecheck` and `npm run build`. Expected: all pass.

- [ ] **Step 5: Try it in a browser** at 390px and 1280px wide, against a local app with a throwaway Postgres: load, load again, keep both, finish, develop, remove each way. Check that Stock shows the right count after each step, and compare the look with the Stock page. Fix what is off.

- [ ] **Step 6: Docs.** `CLAUDE.md`: a "Loaded rolls (#150)" entry covering the table, view, lock order, `loaded_roll_id`, the MCP guard and the UI, and correct the lines that define `stock_levels`. Main spec: section 3 (table, stock rule), 5 (routes), 6 (tools), 9 (Log page). Backlog: mark F10 done.

- [ ] **Step 7:** Run the full backend and frontend checks once more. Expected: all pass.

- [ ] **Step 8: Commit** `feat: track loaded cameras`
