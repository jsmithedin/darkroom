# shadcn/ui, stage 1: foundation and loaded cameras

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tailwind and shadcn/ui work beside `global.css`, and the shared pieces and the Log screen's loaded cameras use them.

**Architecture:** `src/styles/theme.css` is the one stylesheet entry: it sets the layer order, imports Tailwind, puts `global.css` in the `legacy` layer and holds the theme. Components live in `src/components/ui`; our shared pieces are built from them.

**Tech Stack:** Tailwind 4, shadcn CLI 4 (`base-nova`), Base UI 1, React 19, Vite 8, Vitest 5.

**Spec:** `docs/superpowers/specs/2026-12-31-shadcn-ui-design.md`

## Global Constraints

- Node 22 (`frontend/.nvmrc`). Commands run in `frontend/`.
- Layer order: `theme, base, legacy, components, utilities`.
- Controls at least 44px tall (`min-h-touch`); fields 16px text at every width.
- No accent colour outside `filmboxes/`; no `'unsafe-inline'`; no positioned select.
- Tests find controls by role and label, as now. None is weakened.

## Review Focus

- A long camera or film name in a narrow sheet: the select shrinks, the page does not scroll sideways (Task 2, browser check).
- Tapping a checkbox's text, not only its box, toggles it (Task 4).
- Escape, the backdrop and Cancel each close the sheet once, and focus returns to the button that opened it (Task 3).
- A failed save keeps the sheet open with what was typed (existing `LoadedRolls` tests, Task 4).
- A sheet taller than the phone scrolls to its last button, above the home indicator (Task 3, browser check).

---

### Task 1: Tailwind beside the old stylesheet

**Files:** create `src/styles/theme.css`, `src/lib/utils.ts`, `components.json`, `src/test/builtCss.ts`; modify `package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src/main.tsx`, `src/styles/global.css`, `src/styles/touch.test.tsx`, `src/components/Breakdown.tsx`, `src/pages/Stock.tsx`.

**Produces:** alias `@/` for `src/`; utilities `min-h-touch`, `size-touch` (44px); `builtCss` provided to tests by a Vitest global setup; `--film` for a film's colour.

- [x] Screenshot every screen from the current build at 390px and 1280px, served with the real policy and a stubbed API.
- [x] In `touch.test.tsx`, use `inject("builtCss")` instead of the file, and add a test that an `<input className="text-sm">` computes to 14px: it fails until utilities beat the bare `input` rule.
- [x] `src/test/builtCss.ts`: a global setup that runs Vite's `build({ write: false })` and provides the CSS of all chunks joined.
- [x] Install `tailwindcss @tailwindcss/vite`, run `shadcn init -b base -p nova`, then: remove the Geist font, move `shadcn` to `devDependencies`, replace the generated colours with ours, and add `class="dark"` to `<html>`.
- [x] Rename `--accent` to `--film` in `global.css`, `Breakdown.tsx` and `Stock.tsx`.
- [x] Typecheck, tests, build pass; screenshots match the first set, or each difference is explained. Commit.

### Task 2: Components at our sizes, and the shared pieces

**Files:** create `src/components/ui/{button,input,textarea,native-select,checkbox,label,alert,badge,dialog}.tsx`, `src/components/CheckField.tsx`, `src/components/ui/sizes.test.tsx`; modify `RefSelect.tsx`, `FilterButton.tsx`, `ErrorNote.tsx`.

**Produces:** `Button` with `variant: "default" | "secondary" | "ghost" | "destructive" | "link"` (`default` is the filled one, as in shadcn) and `size: "default" | "lg" | "icon"`; `buttonVariants` for links; the props of `RefSelect`, `FilterButton` and `ErrorNote` do not change.

- [x] `sizes.test.tsx`: with the built CSS, every `Button` variant and size, `Input`, `Textarea` and `NativeSelect` has a minimum height of at least 44px, and the fields compute to 16px. See it fail on the generated files.
- [x] Add the components with the CLI and change their sizes and variants.
- [x] Move the three shared pieces over. Their existing tests pass unchanged.
- [x] Commit.

### Task 3: `Sheet` on Dialog

**Files:** modify `src/components/Sheet.tsx`; create `src/components/Sheet.test.tsx`.

**Interfaces:** `Sheet({ label, onClose, children })`, unchanged. It is open while it is mounted.

- [x] Tests: it is a dialog with its label as the name; Escape and a click outside each call `onClose` once; a click inside does not; focus returns to the opener when it goes.
- [x] Build it from `Dialog` with `open` and `onOpenChange`: at the bottom below 40rem, centred and 27rem wide above, no taller than the screen less the safe area, scrolling inside. Remove the old `.sheet` rules and the `<dialog>` stand-ins in `src/test/setup.ts`.
- [x] Commit.

### Task 4: Loaded cameras, and the rules

**Files:** modify `src/components/LoadForm.tsx`, `src/components/LoadedRolls.tsx`, `src/components/LoadedRolls.test.tsx`, `CLAUDE.md`.

- [x] Test: clicking the text "Take from stock" clears the box, and the save sends `counts_against_stock: false`.
- [x] Replace the controls following the design's table. No class from the old control styles is left in either file.
- [x] `CLAUDE.md`, Frontend: the agreed rules (spec, Decisions), in the present tense and true at this commit.
- [x] Full checks, then a browser run under the real policy at both widths: open the sheet, tab through it, save, and confirm no policy errors. Report the first-load size. Commit.
