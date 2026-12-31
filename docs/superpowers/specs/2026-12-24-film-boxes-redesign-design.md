# Film boxes: frontend redesign

Approved 2026-12-24 from mockups of the phone screens, desktop Stock and the boxes.

## Why

The app works but every screen is the same green-black with one yellow, so 49 kinds of stock look like 49 grey rows. It should feel like it belongs to someone who shoots film. It is used on desktop, on a phone, and pinned to the iOS home screen.

## Goals

- Every film is shown as its box, drawn to look like the real one. **Any colour on screen is a film**; everything else is neutral grey and white (errors and delete stay red).
- The box shape shows the format: 35mm is short, 120 is long. In Stock, piles hint at quantity and the exact number is printed underneath.
- On a phone (and pinned), a fixed bottom bar: Log, History, Stock, Stats, More. On desktop, all ten sections in a side rail.
- History and Stock lead with content; their filters sit behind a Filter button.
- One bundled typeface (Archivo, with its condensed widths) so it looks the same on every device.
- A new icon.

## Non-goals and constraints

- No backend, API or data changes. Dark only. Routes stay as they are (`/dashboard` is labelled Stats).
- The repo is public and must stay so: `ops/deploy/deployer.py` reads the public GitHub API without credentials. So boxes are **drawn as SVG with type**; no logo files and no shop photos are committed.
- 44px touch targets and 16px inputs (`touch.test.tsx`).
- Must work under the CSP on `task-130-security-defaults` (`default-src 'self'`): no `style="…"` in markup strings, no `dangerouslySetInnerHTML`, no remote fonts. React's `style` prop is fine (it goes through CSSOM).
- Chart.js stays out of the main bundle.

## Approaches considered

1. **Draw the boxes in SVG (chosen):** sharp at any size, one consistent set, small, nothing copied. Each new film needs a drawing, so there is a plain fallback.
2. **Shop photos:** real, but they carry promo stickers, odd angles and cans instead of boxes, and would be republished by a public repo.
3. **Flat colour per film:** least work, but not what was asked for ("make the boxes look like the films they relate to").

## Design

- **Palette:** page `#2b2b2b`, raised `#363636`, sunk (fields, bars) `#1f1f1f`, line `#4b4b4b`, text `#f4f4f2`, muted `#b9b9b6`, danger `#ff9b95`. The primary button is white with dark text.
- **Film boxes:** matched on the film's name with forgiving patterns ("HP5", "Ilford HP5+", "hp5 plus" are one box), because names are editable. A film with no drawing gets a plain box carrying its name. Boxes are decorative: the film's name is always real text beside them.
- **Stock:** shelves per film type, 35mm then 120. Tapping a box opens its recount in a sheet, so the place on the page is kept. Films running low carry a white "Low" tag; the Running low panel stays.
- **Log:** the film's box with EI, push or pull, developer and time fills in as you type. Film comes first. On a phone the save button stays above the bottom bar.
- **History:** grouped by month, the subject as the headline (the film's name when there is no subject).
- **Stats:** this year in white against last year in grey; film rows use boxes and film colours, other breakdowns are neutral.
- **Purchases, Dev times, Reference (films):** boxes beside each film. Dev times and Activity get proper titles and buttons (#125), and flagged stocktake rows are highlighted (#125).
- **iOS pinned:** `viewport-fit=cover`, safe-area padding on every edge, translucent status bar with a solid strip behind it.

## Left to the builder

Icon artwork, spacing, and the exact drawing of each box. Thirteen films have no drawing yet for want of a reference: Analogue Revival Sound Snap, FilmNeverDie Kiro, Flic Film Chrome, Harman Phoenix (the first one), Kodak Vericolor 3, Les Ateliers Marinette M101, Lucky Colour 200, Reflx 800, Rollei Ortho 25 Plus, Rollei Retro 400s, Rollei RPX 400, Rollei Superpan 200 and Shanghai GP3.
