# Loaded cameras: design

Date: 2026-12-28. Status: approved in conversation. Issue: #150 (backlog F10).

## Why

Darkroom only knows about developed rolls, so film sitting in a camera still counts as in the freezer. A roll should leave stock when it is loaded. Knowing what is in each camera, and at what EI, comes with it.

**Goals:** stock is right from the moment of loading; see what is loaded and what is waiting to be developed; finish the entry at development without retyping.

**Non-goals:** lens, subject or frame notes at loading; a per-camera "has film backs" setting; changing what the statistics count; offline use.

**Anti-goals:** a roll taken from stock twice; extra taps for the usual one-roll camera; losing the option to log a developed roll directly.

## Approaches

1. **A separate record until development (chosen).** A loaded roll has its own table and counts against stock. Developing turns it into a normal roll in one transaction. History, stats, spend and dev times never see unfinished entries.
2. One roll record with development filled in later. Every query over rolls would have to skip unfinished ones, and missing one gives wrong numbers.
3. Only a stock entry at loading. Does not know the camera, and relies on unticking "Counts against stock" at development.

## Behaviour

**Loading.** Camera, film, format, EI, date, factory or bulk, optional notes. Format comes from the camera's last roll and EI starts at box speed. It takes one roll from stock and is refused when there is none, like logging. "Take from stock" can be unticked when the stock count already leaves the roll out, such as film loaded before a recount.

**Camera already loaded.** The roll in it is marked finished on the new roll's loading date. Only then, the form shows one extra box, unticked: "Keep the Pan F in use too (it's in another back)". Ticked, the camera has two rolls in use. This covers the Bronica and works for any camera.

**Finished.** Moves a roll from "In cameras" to "Waiting to be developed".

**Developing.** Works from either list. Opens the usual log form with camera, film, format, EI, source and notes filled in; lenses come from the camera's last roll as now. Saving creates the roll and removes the loaded record together. The new roll keeps the loaded record's stock choice, so stock does not move, and its loading date. If the film or format is corrected on the form, stock moves from one to the other.

**Mistakes.** A loaded roll can be edited, including moving it back into the camera. Removing one asks what happened: "Put back in stock" or "Wasted". Wasted film stays out of stock and appears in the stock history as one roll gone, with the camera named.

**Logging directly** works as before. If the camera, film and format match a loaded or waiting roll, the form offers to use that one, so the roll is not taken from stock twice.

**Statistics** still count developed rolls by development date.

**Claude.** Can list loaded rolls, load a camera, and change or finish a loaded roll. When logging a roll that matches a loaded one, it must say which it is or that it is a different roll. Removing stays in the app only, following the no-delete rule.

```
In cameras                       [Load a camera]
  Contax RX    HP5 35mm    EI 1600   12 Dec
               [Finished]  [Develop]  [Edit]
Waiting to be developed
  Bessa R2     FP4 35mm    EI 125     3 Dec
               [Develop]  [Edit]
```

## Data

- `loaded_rolls`: `camera_id`, `film_id`, `format_id`, `ei`, `loaded_on`, `finished_on` (null while in the camera, never before `loaded_on`), `source`, `counts_against_stock`, `notes`, plus the usual audit columns.
- `rolls.loaded_on` (null): copied at development, so the date is not lost. It is in the API and exports, not on screen.
- The `stock_levels` view also subtracts loaded rolls that count against stock.
- `loaded_rolls` joins the CSV export.

## My calls, open to correction

- The section sits at the top of the Log page.
- Remove lives inside Edit, so the list has fewer buttons.
- A loaded roll can still be developed after its camera or film has been archived or sold, and with a lens archived since it was loaded.
- Tapping Develop while a half-typed entry is on the form asks before replacing it.

## Left to the builder

Spacing and exact styling within the film boxes look; no new accent colour.
