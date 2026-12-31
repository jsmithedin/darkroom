# Stats in Two Tabs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Stats page with a "This year" tab (tallies, stock, running low) and a "Past years" tab (year-by-year comparison), and make running low use twelve months of pace.

**Architecture:** A new service module fetches the rolls in a date range with one query and counts them in Python, behind two new endpoints and two new MCP tools. The existing `get_stats` stays as it is for Claude. The Dashboard page becomes a tab shell over two page components; the chart and breakdown components are generalised and reused by both.

**Tech Stack:** FastAPI, SQLAlchemy async, Postgres 16, Pydantic; React 19, TanStack Query, react-router 7, Chart.js 4, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-28-stats-tabs-design.md`

## Global Constraints

- No migration and no new dependency. Built from `main`, separate from PR #180.
- `GET /api/stats` and MCP `get_stats` keep their current response.
- "Today" is `london_today(datetime.now(UTC), settings.timezone)`; rolls are counted by `dev_date`, and rolls dated after today are never counted.
- Year window: 1 January to today. Last 12 months: `today - 364` to `today`, compared with `today - 729` to `today - 365`.
- Comparison: this year and up to four before it, newest first, none before the first logged roll.
- Running low: at least 3 rolls in 365 days (today included) and 90 days or less of stock at that pace.
- Colour comes only from film boxes. Changes read `+4`, `-6` or `0` in plain text, never green or red.
- 44px touch targets (`touch.test.tsx`). Chart.js stays out of the main bundle. No inline `style` strings; React's `style` prop is fine.
- Backend commands from the repo root; frontend commands from `frontend/` with Node >= 20.19 (`/usr/bin/node`).
- End every commit message with `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`.

## Review Focus

1. **1 January, nothing developed yet:** both tabs still work, showing 0 for the new year, and whole years still show last year's rolls. (Tasks 2, 3)
2. **A roll dated in the future by mistake:** left out of every tally, total and chart. (Tasks 2, 3)
3. **A year with no rolls between two that have some:** shown as 0, not skipped. (Task 3)
4. **One request failing:** the other panels stay, and the failed one offers "Try again". (Tasks 5, 6)
5. **An unknown value in the address (`?tab=x&period=y`):** opens This year, calendar year. (Task 5)

---

### Task 1: Running low over twelve months

**Files:**
- Modify: `backend/app/services/stats.py` (constants and the comments above and inside `low_stock`)
- Modify: `backend/app/mcp/read_tools.py` (`get_low_stock` docstring), `plugins/darkroom-skills/skills/darkroom-stock/SKILL.md:20`, `CLAUDE.md` (the "Low stock (#68)" line)
- Test: `backend/tests/test_stats.py`

**Interfaces:**
- Produces: `WINDOW_DAYS = 365`, `MIN_ROLLS = 3`, `COVER_DAYS = 90`. The `LowStock` shape is unchanged.

- [ ] **Step 1: Write the failing test**

```python
async def test_low_stock_catches_film_used_slowly_but_steadily(
    authed: AsyncClient, gear: dict[str, str], db_session: AsyncSession
) -> None:
    for month in (2, 4, 5, 7, 8, 9, 11):
        await add_roll(authed, gear, f"2026-{month:02}-10")
    [row] = await low_stock(db_session, date(2026, 12, 28))
    assert (row.rolls_remaining, row.rolls_developed, row.window_days) == (0, 7, 365)
```

- [ ] **Step 2: Move the existing low-stock tests to the new rule**
  - `test_low_stock_rule`: stock up 1, expect `(1, 6, 60)`; one more roll in stock gives `[]`.
  - `test_low_stock_needs_regular_use_and_ignores_purchases`: the outside day is `2025-11-23`, the inside day `2025-11-24`.
  - `test_low_stock_negative_balance_archived_and_edges`: add rolls on `2026-11-20` and `2026-11-19` too and expect `(5, 1)`; the later assertions stay.
  - `test_low_stock_endpoint_shape`: `window_days == 365`.
- [ ] **Step 3: Run** `uv run pytest backend/tests/test_stats.py -k low_stock`. Expected: FAIL on the new and moved figures.
- [ ] **Step 4: Change the constants** and every sentence that states the old rule: "at least 3 rolls developed in the last 365 days, and 90 days or less of stock at that pace".
- [ ] **Step 5: Run** the same command, then `python scripts/sync_skill_rules.py --check`. Expected: PASS, no differences.
- [ ] **Step 6: Commit** `feat: judge running low on twelve months of use`

---

### Task 2: Tallies for this year and the last 12 months

**Files:**
- Create: `backend/app/services/period_stats.py`
- Modify: `backend/app/schemas/stats.py`, `backend/app/api/stats.py`, `backend/app/mcp/read_tools.py`
- Test: `backend/tests/test_period_stats.py` (move `add_roll` from `test_stats.py` to `backend/tests/support.py`; both files import it), `backend/tests/mcp/test_read_tools.py`

**Interfaces:**
- Produces, in `schemas/stats.py`:

```python
Period = Literal["year", "last12"]


class PeriodPoint(BaseModel):
    year: int
    month: int
    count: int
    cumulative: int | None  # null for months still to come


class PeriodStats(BaseModel):
    period: Period
    start: date
    end: date  # today
    total: int
    previous_total: int
    points: list[PeriodPoint]
    breakdowns: dict[str, list[BreakdownRow]]
```

- Produces, in `services/period_stats.py`:

```python
KINDS = ("camera", "film", "developer", "format", "type", "source")


@dataclass(frozen=True)
class RollFact:
    day: date
    items: dict[str, tuple[UUID | None, str]]  # kind -> (id, name); type and source have no id


async def roll_facts(db: AsyncSession, start: date, end: date) -> list[RollFact]: ...
async def get_period(db: AsyncSession, period: Period, today: date) -> PeriodStats: ...
```

- `GET /api/stats/period?period=year|last12` (default `year`, `films:read`) and MCP tool `get_period_stats(period="year")`, both returning `PeriodStats`.

- [ ] **Step 1: Write the failing tests** in `test_period_stats.py`

```python
async def test_year_counts_to_today_against_the_same_date(authed, gear, db_session) -> None:
    for day in ("2025-03-01", "2025-08-01", "2026-01-05", "2026-03-02", "2026-03-20"):
        await add_roll(authed, gear, day)
    stats = await get_period(db_session, "year", date(2026, 3, 10))
    assert (stats.start, stats.end) == (date(2026, 1, 1), date(2026, 3, 10))
    assert (stats.total, stats.previous_total) == (2, 1)  # 20 March is in the future
    assert [p.month for p in stats.points] == list(range(1, 13))
    assert [p.cumulative for p in stats.points] == [1, 1, 2] + [None] * 9
    assert stats.points[2].count == 1


async def test_last_12_months_is_365_days(authed, gear, db_session) -> None:
    for day in ("2024-12-29", "2025-12-28", "2025-12-29", "2026-12-28"):
        await add_roll(authed, gear, day)
    stats = await get_period(db_session, "last12", date(2026, 12, 28))
    assert (stats.start, stats.end) == (date(2025, 12, 29), date(2026, 12, 28))
    assert (stats.total, stats.previous_total) == (2, 2)
    assert (stats.points[0].year, stats.points[0].month) == (2025, 12)
    assert (stats.points[-1].year, stats.points[-1].month) == (2026, 12)
    assert len(stats.points) == 13  # the first month is a part month
    assert sum(p.count for p in stats.points) == stats.total
    assert stats.points[-1].cumulative == 2


async def test_last_12_months_can_span_exactly_twelve(db_session) -> None:
    stats = await get_period(db_session, "last12", date(2026, 7, 31))
    assert [(p.year, p.month) for p in stats.points][0] == (2025, 8)
    assert len(stats.points) == 12


async def test_period_on_new_years_day(authed, gear, db_session) -> None:
    await add_roll(authed, gear, "2026-12-28")
    year = await get_period(db_session, "year", date(2027, 1, 1))
    assert (year.total, year.previous_total) == (0, 0)
    assert year.breakdowns["film"] == []
    recent = await get_period(db_session, "last12", date(2027, 1, 1))
    assert recent.total == 1


async def test_period_breakdowns_ranked_with_archived_items(authed, gear, db_session) -> None:
    for camera in ("camera", "camera", "camera2"):
        await add_roll(authed, gear, "2026-02-01", camera_id=gear[camera])
    await authed.post(f"/api/cameras/{gear['camera2']}/archive")
    stats = await get_period(db_session, "year", date(2026, 3, 1))
    assert set(stats.breakdowns) == set(KINDS)
    assert [(r.name, r.count) for r in stats.breakdowns["camera"]] == [
        ("Nikon FM2", 2),
        ("Olympus XA", 1),
    ]
    assert all(sum(r.count for r in rows) == 3 for rows in stats.breakdowns.values())
    assert stats.breakdowns["source"][0].id is None
```

  Endpoint tests in the same file: signed out gives 401; `?period=decade` gives 422; no parameter gives `period == "year"`. In `test_read_tools.py` add `"get_period_stats"` to `READ_TOOLS` and a `matches_rest` test for `{"period": "last12"}`.

- [ ] **Step 2: Run** `uv run pytest backend/tests/test_period_stats.py`. Expected: FAIL, no module `app.services.period_stats`.
- [ ] **Step 3: Implement.** `roll_facts` is one SELECT of `dev_date` plus the ids, names, `Film.type` and `Roll.source`, joined to camera, film, developer and format. `get_period` calls it once for the previous start to today and splits by date, so both totals come from one snapshot. Ranking is count descending, then name ignoring case. The previous year's end uses `monthrange`, as `get_stats` does.
- [ ] **Step 4: Add the endpoint and the MCP tool.** Docstring: "Rolls developed this year or in the last 12 months, by month, with breakdowns and the total for the period before (the same dates last year, or the 12 months before)."
- [ ] **Step 5: Run** `uv run pytest backend/tests/test_period_stats.py backend/tests/test_stats.py backend/tests/mcp/test_read_tools.py && uv run mypy backend/app && uv run ruff check . && uv run ruff format --check .` Expected: PASS.
- [ ] **Step 6: Commit** `feat: roll tallies for this year and the last 12 months`

---

### Task 3: Compare years

**Files:**
- Modify: `backend/app/services/period_stats.py`, `backend/app/schemas/stats.py`, `backend/app/api/stats.py`, `backend/app/mcp/read_tools.py`
- Modify: `README.md:40,44`, `plugins/darkroom-skills/skills/darkroom-logs-and-stats/SKILL.md`, `plugins/darkroom-skills/.claude-plugin/plugin.json` (0.5.0 to 0.6.0), `CLAUDE.md` (the "Stats (Task 5.2)" line)
- Test: `backend/tests/test_compare_years.py`, `backend/tests/mcp/test_read_tools.py`

**Interfaces:**
- Consumes: `roll_facts`, `RollFact`, `KINDS` from Task 2; `MonthPoint`.
- Produces:

```python
class YearSummary(BaseModel):
    year: int
    end: date  # the last day counted
    rolls: int
    films: int  # different films
    cameras: int
    monthly: list[MonthPoint]  # twelve; cumulative is null after the month of `end`


class CompareRow(BaseModel):
    id: UUID | None = None
    name: str
    counts: list[int]  # one per year, in the order of `years`
    change: int | None  # this year less last year; null with one year


class YearComparison(BaseModel):
    whole_years: bool
    today: date
    years: list[YearSummary]  # newest first
    breakdowns: dict[str, list[CompareRow]]


async def compare_years(
    db: AsyncSession, today: date, whole_years: bool = False
) -> YearComparison: ...
```

- `GET /api/stats/compare?whole_years=true|false` (default false, `films:read`) and MCP tool `compare_years(whole_years=False)`.

- [ ] **Step 1: Write the failing tests**

```python
async def test_compares_to_the_same_date_or_whole_years(authed, gear, db_session) -> None:
    for day in ("2025-02-01", "2025-11-01", "2026-02-01", "2026-05-01"):
        await add_roll(authed, gear, day)
    to_date = await compare_years(db_session, date(2026, 6, 30))
    assert [(y.year, y.end, y.rolls) for y in to_date.years] == [
        (2026, date(2026, 6, 30), 2),
        (2025, date(2025, 6, 30), 1),
    ]
    assert to_date.years[1].monthly[6].cumulative is None
    whole = await compare_years(db_session, date(2026, 6, 30), whole_years=True)
    assert [(y.end, y.rolls) for y in whole.years] == [
        (date(2026, 6, 30), 2),
        (date(2025, 12, 31), 2),
    ]
    assert whole.years[1].monthly[11].cumulative == 2


async def test_rows_keep_items_no_longer_used(authed, gear, db_session) -> None:
    await add_roll(authed, gear, "2025-02-01", camera_id=gear["camera2"])
    await add_roll(authed, gear, "2025-02-02", camera_id=gear["camera2"])
    await add_roll(authed, gear, "2026-02-01")
    result = await compare_years(db_session, date(2026, 6, 30))
    assert [(r.name, r.counts, r.change) for r in result.breakdowns["camera"]] == [
        ("Nikon FM2", [1, 0], 1),
        ("Olympus XA", [0, 2], -2),
    ]
    assert [(y.films, y.cameras) for y in result.years] == [(1, 1), (1, 1)]


async def test_five_years_at_most_and_empty_years_are_zero(authed, gear, db_session) -> None:
    for day in ("2020-01-01", "2022-01-01", "2026-01-01"):
        await add_roll(authed, gear, day)
    result = await compare_years(db_session, date(2026, 6, 30))
    assert [(y.year, y.rolls) for y in result.years] == [
        (2026, 1),
        (2025, 0),
        (2024, 0),
        (2023, 0),
        (2022, 1),
    ]


async def test_starts_at_the_first_logged_year(authed, gear, db_session) -> None:
    empty = await compare_years(db_session, date(2026, 6, 30))
    assert [y.year for y in empty.years] == [2026]
    await add_roll(authed, gear, "2026-09-01")  # in the future: not counted
    one = await compare_years(db_session, date(2026, 6, 30))
    assert [(y.year, y.rolls) for y in one.years] == [(2026, 0)]
    await add_roll(authed, gear, "2025-01-05")
    new_year = await compare_years(db_session, date(2027, 1, 1), whole_years=True)
    assert [(y.year, y.rolls) for y in new_year.years] == [(2027, 0), (2026, 1), (2025, 1)]


async def test_one_year_has_no_change(authed, gear, db_session) -> None:
    await add_roll(authed, gear, "2026-01-01")
    result = await compare_years(db_session, date(2026, 6, 30))
    assert result.breakdowns["film"][0].change is None


async def test_29_february_counts_earlier_years_to_the_28th(authed, gear, db_session) -> None:
    for day in ("2023-02-28", "2023-03-01", "2024-02-29"):
        await add_roll(authed, gear, day)
    result = await compare_years(db_session, date(2024, 2, 29))
    assert [(y.end, y.rolls) for y in result.years] == [
        (date(2024, 2, 29), 1),
        (date(2023, 2, 28), 1),
    ]
```

  Also: signed out gives 401; add `"compare_years"` to `READ_TOOLS` with a `matches_rest` test for `{"whole_years": True}`.

- [ ] **Step 2: Run** `uv run pytest backend/tests/test_compare_years.py`. Expected: FAIL, cannot import `compare_years`.
- [ ] **Step 3: Implement.** The first year is the year of `min(dev_date)` over rolls up to today, or this year when there are none. Fetch facts once for 1 January of the oldest shown year to today, then drop those after each year's `end`. Rows sort by `counts` descending, compared element by element, then by name ignoring case.
- [ ] **Step 4: Add the endpoint and the MCP tool.** Docstring: "Compare this year with up to four before it: rolls, films and cameras used, months, and counts per film, camera, developer, format, type and source. By default every year is counted to today's date; whole_years counts finished years in full."
- [ ] **Step 5: Update the docs.** README names both endpoints and both tools. The skill lists both tools and says comparisons across years come from `compare_years`, and "last 12 months" from `get_period_stats`. CLAUDE.md names `services/period_stats.py`.
- [ ] **Step 6: Run** `uv run pytest`, mypy, both ruff commands and `python scripts/sync_skill_rules.py --check`. Expected: PASS, coverage at least 95%.
- [ ] **Step 7: Commit** `feat: compare this year with past years`

---

### Task 4: Chart and tallies ready for both tabs

**Files:**
- Modify: `frontend/src/components/MonthlyChart.tsx`, `frontend/src/components/Breakdown.tsx`, `frontend/src/pages/Dashboard.tsx` (call sites only), `frontend/src/pages/Dashboard.test.tsx` (chart mock), `frontend/src/styles/global.css`
- Test: `frontend/src/components/Breakdown.test.tsx`

**Interfaces:**
- Produces:

```ts
export interface Series { label: string; counts: number[]; cumulative: (number | null)[] }
export function MonthlyChart(props: {
  series: Series[];            // newest first
  labels: string[];            // one per point, starting with the month's three letters: "Dec" or "Dec 2025"
  label: string;               // accessible name of the monthly view
  start?: "monthly" | "total"; // default "monthly"
}): JSX.Element
export const MONTHS: string[];

export function Breakdown(props: {
  title: string;
  rows: BreakdownRow[];
  films?: (row: BreakdownRow) => BoxedFilm;
  limit?: number;                         // show this many, then a "Show all N" button
  link?: (row: BreakdownRow) => string;   // the name links here
}): JSX.Element
```

- [ ] **Step 1: Install** with `cd frontend && npm ci`. Expected: `npm test` passes before any change.
- [ ] **Step 2: Write the failing tests** in `Breakdown.test.tsx`, with ten rows named `Film 1` to `Film 10`

```tsx
it("shows the first few and the rest on request", async () => {
  const { user } = renderApp(<Breakdown title="Films" rows={rows} limit={8} />);
  expect(screen.getAllByRole("listitem")).toHaveLength(8);
  await user.click(screen.getByRole("button", { name: "Show all 10" }));
  expect(screen.getAllByRole("listitem")).toHaveLength(10);
  await user.click(screen.getByRole("button", { name: "Show fewer" }));
  expect(screen.getAllByRole("listitem")).toHaveLength(8);
});
it("has no button when everything fits", () => {
  renderApp(<Breakdown title="Films" rows={rows.slice(0, 8)} limit={8} />);
  expect(screen.queryByRole("button")).not.toBeInTheDocument();
});
it("links names when asked", () => {
  renderApp(<Breakdown title="Films" rows={rows} link={(r) => `/rolls?film=${r.id}`} />);
  expect(screen.getByRole("link", { name: "Film 1" })).toHaveAttribute("href", "/rolls?film=f1");
});
```

- [ ] **Step 3: Run** `npx vitest run src/components/Breakdown.test.tsx`. Expected: FAIL.
- [ ] **Step 4: Implement both components.** Links and the button are at least 44px high. The axis shows the first three letters of each label, or the first letter below 480px; the tooltip shows the whole label. Series are told apart by position, for lines and bars alike:

```ts
const STYLES = [
  { colour: "--fg", dash: [] }, { colour: "--mute", dash: [] }, { colour: "--past", dash: [] },
  { colour: "--mute", dash: [6, 4] }, { colour: "--past", dash: [2, 4] },
];
```

- [ ] **Step 5: Adapt `Dashboard.tsx`** to the new props with no change in what it shows, and the chart mock to read `series`.
- [ ] **Step 6: Run** `npm run typecheck && npm test`. Expected: PASS.
- [ ] **Step 7: Commit** `refactor(ui): chart any number of years, shorten long tallies`

---

### Task 5: The tabs and This year

**Files:**
- Modify: `frontend/src/pages/Dashboard.tsx` (becomes the tab shell), `frontend/src/api/stats.ts`, `frontend/src/styles/global.css`, `frontend/src/styles/touch.test.tsx` (mock `/api/stats/period`)
- Create: `frontend/src/pages/stats/ThisYear.tsx`, `frontend/src/pages/stats/PastYears.tsx`, `frontend/src/pages/stats/shared.tsx` (`Failed`, `plural`, `LABELS`, moved from Dashboard)
- Test: `frontend/src/pages/Dashboard.test.tsx` (rewritten), `frontend/src/pages/stats/ThisYear.test.tsx`

**Interfaces:**
- Consumes: `PeriodStats` from Task 2; `MonthlyChart`, `Breakdown` from Task 4; `useLowStock`, `useStock(false)` from `api/stock.ts`; `useCameraIdle`.
- Produces: `usePeriodStats(period: "year" | "last12")`, query key `["stats", "period", period]`; `ThisYear()` and `PastYears()`. `PastYears` holds only the existing spend panel until Task 6. `useStats` and the `Stats` type go, being unused.

- [ ] **Step 1: Write the failing tests.** The mock API serves the figures below: `year` starts 2026-01-01, ends 2026-12-28, total 60, previous 59; `last12` starts 2025-12-29, total 61, previous 58.

```tsx
// Dashboard.test.tsx
it("opens This year, and ignores values it does not know", async () => {
  renderApp(<Dashboard />, "/dashboard?tab=x&period=y");
  expect(screen.getByRole("tab", { name: "This year" })).toHaveAttribute("aria-selected", "true");
  expect(await screen.findByText("60 rolls in 2026, 1 more than at this point in 2025")).toBeInTheDocument();
});
it("opens the tab named in the address", () => {
  renderApp(<Dashboard />, "/dashboard?tab=past");
  expect(screen.getByRole("tab", { name: "Past years" })).toHaveAttribute("aria-selected", "true");
});

// ThisYear.test.tsx
it("switches to the last 12 months", async () => {
  const { user } = renderApp(<ThisYear />, "/dashboard");
  await user.click(await screen.findByRole("button", { name: "Last 12 months" }));
  expect(await screen.findByText("61 rolls in the last 12 months, 3 more than in the 12 before")).toBeInTheDocument();
});
it("links a film and a camera to their rolls in the period", async () => {
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByRole("link", { name: "Ilford HP5" })).toHaveAttribute(
    "href", "/rolls?film=f1&from=2026-01-01&to=2026-12-28");
  expect(screen.getByRole("link", { name: "Contax RX" })).toHaveAttribute(
    "href", "/rolls?camera=c1&from=2026-01-01&to=2026-12-28");
});
it("says how long low film will last", async () => {
  // HP5 35mm: 1 left, 45 days. Fomapan 100 35mm: 0 left, on_bulk_spool. Pan F 120: 1 left, 9 days.
  renderApp(<ThisYear />, "/dashboard");
  const low = await screen.findByRole("region", { name: "Running low" });
  expect(await within(low).findByText("1 left, about 6 weeks")).toBeInTheDocument();
  expect(within(low).getByText("None left, film on a bulk spool")).toBeInTheDocument();
  expect(within(low).getByText("1 left, about 9 days")).toBeInTheDocument();
  expect(within(low).getByRole("link", { name: "See stock" })).toHaveAttribute("href", "/stock");
});
it("totals the stock by format and type", async () => {
  // HP5 35mm 1, FP4 120 5, Kodak Gold 120 16
  renderApp(<ThisYear />, "/dashboard");
  const stock = await screen.findByRole("region", { name: "In stock" });
  expect(await within(stock).findByText("22 rolls")).toBeInTheDocument();
  expect(stock).toHaveTextContent("120 21");
  expect(stock).toHaveTextContent("35mm 1");
  expect(stock).toHaveTextContent("Black and white 6");
  expect(stock).toHaveTextContent("Colour 16");
});
it("keeps the other panels when one request fails", async () => {
  // /api/stats/period answers 500
  renderApp(<ThisYear />, "/dashboard");
  expect(await screen.findByText(/Could not load the tallies/)).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Try again" })).toBeInTheDocument();
  expect(await screen.findByText("22 rolls")).toBeInTheDocument();
});
```

  Also: an empty low list reads "Nothing running low"; a level period reads "the same as at this point in 2025"; 1 roll reads "1 roll"; the idle camera test moves here from Dashboard.

- [ ] **Step 2: Run** `npx vitest run src/pages/Dashboard.test.tsx src/pages/stats`. Expected: FAIL.
- [ ] **Step 3: Implement the shell.** `role="tablist"` buttons, as in `Purchases.tsx`. The tab is `?tab=past`, the period `?period=last12`; defaults leave the address clean. Update with `{ replace: true }`, as `Rolls.tsx` does.
- [ ] **Step 4: Implement `ThisYear`** in this order: period switch (`aria-pressed` buttons), headline and chart, Running low and In stock, Films and Cameras (limit 8, film boxes on films, idle cameras under cameras), then one section "Also" with format, film type, developer and source as lines such as `35mm 37 · 120 23`. Stock and low panels do not depend on the period request. Fewer than 14 days reads in days, otherwise `Math.round(days / 7)` weeks. Zero or below reads "None left". Chart labels are `MONTHS` for a year and `Dec 2025` style for 12 months.
- [ ] **Step 5: Run** `npm run typecheck && npm test`. Expected: PASS, including `touch.test.tsx`.
- [ ] **Step 6: Commit** `feat(ui): stats tab for this year with stock and running low`

---

### Task 6: Past years

**Files:**
- Modify: `frontend/src/pages/stats/PastYears.tsx`, `frontend/src/api/stats.ts`, `frontend/src/styles/global.css`, `frontend/src/styles/touch.test.tsx` (add a "stats, past years" screen at `/dashboard?tab=past`)
- Create: `frontend/src/pages/stats/CompareTable.tsx`
- Test: `frontend/src/pages/stats/PastYears.test.tsx`

**Interfaces:**
- Consumes: `YearComparison` from Task 3; `MonthlyChart` with `start="total"`; `useSpend`.
- Produces: `useYearComparison(wholeYears: boolean)`, query key `["stats", "compare", wholeYears]`; `CompareTable({ title, years, rows, films?, limit? })`.

- [ ] **Step 1: Write the failing tests.** Three years, 2026 to 2024. Films: HP5 `[8, 1, 0]` change 7, Kentmere 400 `[2, 8, 3]` change -6, Fomapan 400 `[4, 4, 1]` change 0.

```tsx
it("puts the change after last year, then older years", async () => {
  renderApp(<PastYears />, "/dashboard?tab=past");
  const films = await screen.findByRole("table", { name: "Films" });
  expect(within(films).getAllByRole("columnheader").map((c) => c.textContent)).toEqual(
    ["Films", "2026", "2025", "Change", "2024"]);
  const hp5 = within(films).getByRole("row", { name: /Ilford HP5/ });
  expect(within(hp5).getAllByRole("cell").map((c) => c.textContent)).toEqual(["8", "1", "+7", "0"]);
  expect(films).toHaveTextContent("-6");
  expect(within(within(films).getByRole("row", { name: /Fomapan 400/ })).getAllByRole("cell")[2]).toHaveTextContent("0");
});
it("counts to today by default and whole years on request", async () => {
  const { user } = renderApp(<PastYears />, "/dashboard?tab=past");
  expect(await screen.findByRole("button", { name: "Up to 28 December" })).toHaveAttribute("aria-pressed", "true");
  await user.click(screen.getByRole("button", { name: "Whole years" }));
  expect(await screen.findByText("2026 so far, against whole earlier years")).toBeInTheDocument();
  expect(api.calls.some((c) => c.url === "/api/stats/compare?whole_years=true")).toBe(true);
});
it("says when there is nothing to compare", async () => {
  // one year in the response
  renderApp(<PastYears />, "/dashboard?tab=past");
  expect(await screen.findByText("Nothing to compare yet. Past years appear here once there are rolls in more than one.")).toBeInTheDocument();
  expect(screen.queryByRole("table")).not.toBeInTheDocument();
});
it("hides spend until something has a price", async () => {
  // every purchases_pence and bulk_pence is 0
  renderApp(<PastYears />, "/dashboard?tab=past");
  await screen.findByRole("table", { name: "Films" });
  expect(screen.queryByRole("region", { name: "Spend" })).not.toBeInTheDocument();
});
```

  Also: spend shows when one year has a price (keep the `£26.55` assertion); a failed comparison shows "Could not load the comparison" with "Try again" while spend stays; a failed spend request shows its own error while the tables stay.

- [ ] **Step 2: Run** `npx vitest run src/pages/stats/PastYears.test.tsx`. Expected: FAIL.
- [ ] **Step 3: Implement.** Order: count switch (`?count=whole`), a summary table named "Totals" (rolls, films used, cameras used, same columns), the chart opening on running totals, Films and Cameras (limit 8 with "Show all N"), then format, film type, developer and source tables, then spend. Tables sit in `.scroll-x` with the name column kept in view while scrolling. A film's box sits beside its name.
- [ ] **Step 4: Run** `npm run typecheck && npm test && npm run build`. Expected: PASS, with Chart.js still in the Dashboard chunk.
- [ ] **Step 5: Commit** `feat(ui): compare this year with past years`

---

### Task 7: See it working

**Files:**
- Modify: `CLAUDE.md` (frontend stats line: tabs, address parameters, where each panel lives), and whatever the check turns up

- [ ] **Step 1: Run the app** on a throwaway Postgres container with made-up rolls across 2024 to 2026, some stock, one bulk spool and no prices. Never use the live database.
- [ ] **Step 2: Take screenshots** of both tabs at 390px and 1280px wide with the installed Chromium. Check: nothing scrolls sideways except the tables, line styles can be told apart, film links open History with the same number of rolls as the tally, and reload and Back return to the same view.
- [ ] **Step 3: Repeat** with the clock set to 1 January (stub `london_today`) and with a single year of data.
- [ ] **Step 4: Run everything:** `uv run pytest`, mypy, both ruff commands, `npm run typecheck`, `npm test`, `npm run build`, `docker build -t darkroom-check .` and the skills check. Expected: all PASS.
- [ ] **Step 5: Commit** `docs: describe the stats tabs`. Do not push or open a pull request until Jamie says so.
