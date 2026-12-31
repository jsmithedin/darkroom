# Film boxes redesign: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restyle the whole frontend around drawn film boxes, with navigation that works on desktop, on a phone and pinned on iOS.

**Architecture:** A `filmboxes/` module turns a film name into an SVG box front and an accent colour. One `<nav>` serves as side rail or bottom bar through CSS. Pages keep their data hooks and change only their markup.

**Tech stack:** React 19, react-router 7, plain CSS, Chart.js, Vitest. New dependency: `@fontsource-variable/archivo`.

**Spec:** `docs/superpowers/specs/2026-12-24-film-boxes-redesign-design.md`

## Global constraints

- No backend changes. Dark only. No logo files, photos, `dangerouslySetInnerHTML` or remote assets.
- 44px targets, 16px inputs. Colour on screen is a film, or danger red.
- Boxes are `aria-hidden`; the film's name is always real text beside them.

## Review focus

1. A film renamed or spelt differently ("HP5+", "Cinestil BWxx") still gets its box; an unknown or very long name gets a readable plain box. (Task 2)
2. "Fomapan" must not match Pan F, nor "Phoenix" match Phoenix II. (Task 2)
3. Filters that came from a link must not be hidden: the panel starts open and the button counts them. (Task 4)
4. A roll with no subject still has a headline. (Task 4)
5. Opening More, then navigating or pressing Escape, closes it. (Task 1)

### Task 1: Foundations and navigation

**Files:** modify `package.json`, `index.html`, `public/manifest.webmanifest`, `src/main.tsx`, `src/styles/global.css` (rewrite), `src/components/AppShell.tsx`; create `src/components/NavIcon.tsx`; test `AppShell.test.tsx`.

**Produces:** CSS tokens `--bg --up --deep --line --fg --mute --danger`; classes `page-head`, `actions`, `button`, `button.primary|quiet|danger`, `panel`, `cards`, `sheet`.

- [x] Tests: nav has the ten links; `More` toggles `aria-expanded`; Escape and following a link close it; More is marked current on `/purchases`.
- [x] Implement `AppShell` with one `<nav aria-label="Main">`: primary links, a More button, secondary links and Sign out. Rail from 56rem, bar below.
- [x] Tests pass; commit.

### Task 2: Film boxes

**Files:** create `src/filmboxes/designs.tsx`, `src/filmboxes/FilmBox.tsx`, `FilmBox.test.tsx`; modify `src/test/setup.ts` (ignore `svg *` in text queries).

**Produces:** `FilmBox({ film: { name: string; type?: FilmType }, format?: string })`, `filmAccent(name: string): string`, `findDesign(name): Design | undefined`, `isLong(format?: string): boolean`.

- [x] Tests: every drawn film resolves; spelling variants resolve; near misses do not; plain box wraps a long name to at most three lines; 120 gets the long shape; the SVG is `aria-hidden`.
- [x] Implement from the approved mockup; tests pass; commit.

### Task 3: Stock

**Files:** create `src/components/Sheet.tsx`, `src/components/FilterButton.tsx`; modify `src/pages/Stock.tsx`, `src/components/BulkMeter.tsx`; test `Stock.test.tsx`.

**Produces:** `Sheet({ label, onClose, children })` on native `<dialog>`; `FilterButton` and `FilterPanel` (`open`, `count`).

- [x] Tests: tapping a box opens the recount for that film and format; a low film shows Low on the shelf; filters open from the button; existing behaviour tests still hold.
- [x] Implement; tests pass; commit.

### Task 4: History

**Files:** modify `src/components/RecentRolls.tsx`, `src/pages/Rolls.tsx`; tests beside them.

- [x] Tests: month headings; subject is the headline, film name when there is none; panel open with a count when the address has filters.
- [x] Implement; tests pass; commit.

### Task 5: Log

**Files:** modify `src/components/RollForm.tsx`, `src/pages/LogRoll.tsx`; test `RollForm.test.tsx`.

- [x] Tests: the label shows the film's box, `EI 1600`, `Pushed 2 stops`, `Pulled 1 stop`, `Box speed`.
- [x] Implement with film first and the save row sticky on phones; tests pass; commit.

### Task 6: Stats

**Files:** modify `src/pages/Dashboard.tsx`, `src/components/MonthlyChart.tsx`, `src/components/Breakdown.tsx`; test `Dashboard.test.tsx`.

- [x] Tests: the headline compares with last year; film rows have boxes and other rows do not.
- [x] Implement; tests pass; commit.

### Task 7: Everything else

**Files:** modify `Purchases`, `DevTimes`, `Reference`/`RefList`, `Inventory`, `Audit`, `Settings`, `SettingsBulk`, `Login`; extend `touch.test.tsx` to Dev times, Activity, History and Stats.

- [x] Tests: touch test covers the new screens; Dev times and Activity have an `h1`.
- [x] Implement; tests pass; commit.

### Task 8: Icon, docs, final check

- [x] Icons at 180, 192, 512 and maskable 512; update `CLAUDE.md`. (B7 and B10 are tracked in issue #125, not ticked off in `docs/backlog.md`.)
- [x] Typecheck, full test run with coverage floors, production build, screenshots of every screen at 1440, 768, 393 and 320 wide, with iOS safe areas and with the CSP from `task-130` applied. Commit.
