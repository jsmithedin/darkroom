# Standard frontend components (shadcn/ui): design

Date: 2026-12-31. Status: approved in conversation. Issue: #190.

## Why

Jamie wants a more standard toolset so that the code is better. Today every control is a plain element with a class from one 310-line stylesheet, so nothing but habit keeps two buttons the same.

**Goals:** controls come from `src/components/ui`, are typed, and take their colours from one theme; `global.css` shrinks as each screen moves and ends with only what is ours (film boxes, shelves, page layout).

**Non-goals:** a new look; new behaviour; generated API types; the linter (#140); navigation (#145).

**Anti-goals:** two ways to make a button left behind at the end; an accent colour anywhere but the film boxes; library code replacing something the browser already does well on a phone.

## Approaches

1. **Adopt it, moving a group of screens at a time (chosen by Jamie).** Old and new styles live together for a while, so the order in which they apply has to be settled first.
2. A trial on one screen, then decide. Safer, but the decision is already made.
3. Everything in one change. No mixed period, but too large to review, and merging deploys to the live app.

## Decisions

- **Base UI underneath**, style `base-nova`, Tailwind 4 through its Vite plugin. Components are added with the shadcn CLI, then edited: they are our code.
- **Sizes are changed in the components, not at each use.** shadcn's defaults are 32px tall with 14px text. Ours are at least 44px tall, and fields have 16px text at every width.
- **Our greys fill shadcn's theme.** The app is always dark, so there is one set of values, and `<html>` has the `dark` class so that `dark:` styles apply. Chart and sidebar colours are left out. Archivo stays; the font the CLI adds goes.
- **`--accent` changes meaning.** shadcn uses it for a hover grey; `global.css` uses it for a film's colour. The film's becomes `--film`.
- **Layers, in order: theme, base, legacy, components, utilities.** `global.css` goes in `legacy`: above Tailwind's reset, so screens not yet moved look the same, and below its utilities, so moved controls are not overridden by the bare `input` and `label` rules.
- **Selects stay native** (`NativeSelect`), and so do date fields: the phone's own pickers are better, and nothing needs positioning.
- **A control is named by wrapping it in `Label`.** shadcn's `Field` gives each field a group role, which screen readers announce, and needs ids matched by hand.
- **`Sheet` is rebuilt on shadcn's `Dialog`**, placed at the bottom of a phone and the middle of a larger screen as now. `Drawer` adds swiping and several times the code, for nothing we need.
- **Our own shared pieces stay** (`RefSelect`, `ErrorNote`, `FilterButton`, `Sheet`), built from `ui/` components. `FilmBox`, meters and bars have no match and stay as they are. The chart moved to Recharts afterwards, which is what shadcn's chart is built on.
- **The security policy does not change.** Anything that needs `'unsafe-inline'` is not used.
- **Touch sizes are tested against the built CSS**, since Tailwind's sizes are not in `global.css`.

## What replaces what

| Now | Becomes |
|---|---|
| `.button`, `.primary`, `.quiet`, `.danger`, `.link` | `Button`: `secondary`, `default` (with `size="lg"` for the one thing a form is for), `ghost`, `destructive`, `link` |
| Links that look like buttons | `Link` with `buttonVariants` |
| `label` around an `input`, `textarea` | `Label` around an `Input` / `Textarea` |
| `select`, `RefSelect` | `NativeSelect` |
| `label.check` | `CheckField` (ours: `Label` around a `Checkbox`) |
| `.tab[aria-pressed]`, `.chart-modes`, `.switch` | `Choice` (ours: a `ToggleGroup` with exactly one pressed) |
| `.tabs` with `role="tab"` | `Tabs` |
| `.tabs` made of links | `TabLinks` (ours): still links, styled with `buttonVariants` |
| `table`, `.badge`, `.error` | `Table`, `Badge`, `Alert` |

## Order

1. Foundation, shared pieces, and the Log screen's loaded cameras.
2. Log and History (`RollForm`, `RecentRolls`, `Rolls`).
3. Stock and Purchases (with `Stocktake`, `SpoolForm`).
4. Settings, Reference and Inventory (with `RefList`).
5. Stats, Dev times and Activity; then delete what is left of the old control styles.

## Done means

- Typecheck, tests and build pass, with no test weakened to get there.
- In a real browser with the real policy: no policy errors, and screens not yet moved look the same as before.
- The first load is reported before and after (before: 118.6 kB of script and 5.3 kB of CSS, gzipped). Stats stays out of it. After stage 1: 158.1 kB and 10.8 kB; at the end: 164.2 kB and 10.3 kB. The dialog is 19 kB of that and the class-name helpers 11 kB; later stages share them.
- Checked by Jamie on the pinned iPhone app: safe areas, no zoom on focus, pickers. Nothing here can stand in for that.
