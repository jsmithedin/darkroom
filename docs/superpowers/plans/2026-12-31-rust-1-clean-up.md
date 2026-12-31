# Rust Move, Release 1: Clean-up Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Remove the one-off sheet importer and the redundant backend tests, so neither is ported to Rust.

**Architecture:** Deletions only, plus one repaired test. The app's behaviour, API and database schema do not change. The `import_ledger` table and its model stay, because the live database has 265 rows in it and the models must match the migrations.

**Tech Stack:** Python 3.12, pytest, Postgres 16 (testcontainers).

**Spec:** `docs/superpowers/specs/2026-12-31-rust-backend-design.md` (sections "Order" and "Review of the current backend suite"). Issue: #139.

This is the first of four releases. Each has its own plan: 1 clean-up, 2 deploy script and image publishing, 3 the Rust backend, 4 tidy.

## Global Constraints

- No schema change and no new migration. Migration `0007` stays.
- `backend/app/models/imports.py` stays.
- The real `import/` folder is never committed.
- Coverage floor stays at 95%, and no line outside `app/importer` that is covered today may become uncovered.
- Keep `test_purge::test_daily_loop_purges_repeatedly` and `test_python_version`.

## Review Focus

None: no behaviour changes. The risk is losing cover, which Task 2 measures.

---

### Task 1: Remove the sheet importer

**Files:**
- Delete: `backend/app/importer/`, `backend/tests/importer/`, `docs/notes/sheet-import-assumptions.md`
- Modify: `backend/app/models/imports.py` (docstring only), `README.md`, `CLAUDE.md`, `docs/backlog.md`, `docs/notes/repo-protection-and-testing.md`

- [x] **Step 1:** Confirm that the import ran on the live database (`import_ledger` has 117 `tracker` rows) and that the original CSV files still exist outside the repository.
- [x] **Step 2:** Record the baseline: `uv run pytest --cov=app --cov-report=json:<scratch>/before.json`. Expected: 813 passed.
- [x] **Step 3:** Delete the two packages and the note. Say in the `ImportLedger` docstring that the table is kept as history and nothing writes to it.
- [x] **Step 4:** Remove "Importing the Google Sheet" from the README, the three importer bullets from `CLAUDE.md`, and the importer mention in the testing note. Mark H6 as done in the backlog.
- [x] **Step 5:** Run `uv run ruff check . && uv run ruff format --check . && uv run mypy backend/app`, then search for service code that only the importer used. Expected: clean, and nothing unused left behind.
- [x] **Step 6:** Commit: `chore: remove the sheet importer`

### Task 2: Cut the redundant tests and repair one

**Files:**
- Delete: `backend/tests/auth/test_principal.py`
- Modify: the test files named in the spec's "Cut" table
- Test: `backend/tests/stock/test_stock_api.py`

- [x] **Step 1:** Repair the test that never checked its claim:

```python
async def test_rolls_of_other_film_or_format_do_not_affect_stock(
    authed: AsyncClient, gear: dict[str, str]
) -> None:
    await post(authed, purchase(gear, rolls=10))
    await post(authed, purchase(gear, rolls=2, format_id=gear["format120"]))
    await post(authed, purchase(gear, rolls=2, film_id=gear["film2"]))
    for other in ({"format_id": gear["format120"]}, {"film_id": gear["film2"]}):
        resp = await authed.post("/api/rolls", json=roll_body(gear, **other))
        assert resp.status_code == 201, resp.text
    assert await stock(authed) == {
        ("Tri-X", "35mm"): 10,
        ("Tri-X", "120"): 1,
        ("Portra", "35mm"): 1,
    }
```

- [x] **Step 2:** Run it. Expected: PASS. Then prove that it can fail: make the `stock_levels` view ignore format in a scratch run, or drop one purchase, and see it fail.
- [x] **Step 3:** Delete the 28 cases in the spec's "Cut" table (all of it except `test_python_version`), with any helper or import left unused.
- [x] **Step 4:** Run the whole suite with coverage. Expected: 655 passed (813 - 130 - 28), at least 95%.
- [x] **Step 5:** For each cut whose rule is "this is allowed" or "these are summed", break the rule in a scratch copy and see a remaining test fail. Restore the cut test if none does.
- [x] **Step 6:** Compare with the baseline. Expected: no file outside `app/importer` has a newly uncovered line.
- [x] **Step 7:** Commit: `test: drop backend tests that another test already proves`

### Task 3: Release

- [ ] **Step 1:** Push the branch, open the pull request (`Closes #139`), and tick the issue's steps.
- [ ] **Step 2:** When the four checks pass, merge with the owner's go-ahead. **Merging deploys to the live app.**
- [ ] **Step 3:** Check the live app: `/api/health` is 200 with `db: true`, the log has no errors, `darkroom-deploy.service` succeeded.
