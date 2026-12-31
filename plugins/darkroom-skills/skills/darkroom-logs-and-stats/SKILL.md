---
name: darkroom-logs-and-stats
description: Answer questions about the Darkroom film log and statistics: rolls shot or developed over a period, by film, camera, lens or developer, pushed and pulled film, development times, spend, idle cameras and lenses, and year-on-year comparisons. Use when the person asks how many, when, which or how much about their photography or film use.
---

# Logs and statistics

## Tools
- `list_rolls`: filter by date range, film, camera, developer, source (factory or bulk) and text search in subject and notes; newest development date first; returns a total, and takes `offset` for later pages.
- `get_stats`: roll counts by month for a year and the previous year, year-to-date comparison, and breakdowns for that year by camera, lens, film, developer, format, film type, source and exposure (pushed, box speed or pulled).
- `get_period_stats`: this year so far, or the last 12 months (`last12`), by month (each split by format and film type) with the same breakdowns, the total for the period before, and `off_box`: which films were pushed or pulled, at what EI and by how many stops.
- `compare_years`: this year beside up to four before it, with counts per film, camera, lens, developer, format, film type, source and exposure. Counted to today's date in every year unless `whole_years` is true.
- `get_spend`: spend per year (purchases and bulk film in pence), rolls developed and cost per roll.
- `get_camera_idle`, `get_lens_idle`: each camera or lens and when it was last used.
- `get_dev_times`: development times used for a film, EI and developer.
- `list_stock_movements`: stock history (purchases with cost and supplier, bulk loads, gifts, recounts), filtered by film, format, kind and date.
- `get_bulk_rolls`, `get_stock`: current film on hand.

## How to answer
1. Choose the tool that answers the question directly. Counts for one year come from `get_stats` (pass the year), "the last 12 months" from `get_period_stats`, and comparisons across years from `compare_years`, not from counting rows in `list_rolls`. Use the `total` field of `list_rolls` for counts of a filtered set.
2. State the period and basis. Rolls are counted by **development date**, in the UK timezone. For "this year" say the year ("2026 so far, to 24 November").
3. Compare like with like. For year-on-year, use figures counted to the same date (the `compare_years` default), not a full previous year against a part year.
4. Money: convert pence to pounds, and say that cost per roll is the year's spend divided by that year's rolls developed.
5. Lenses are only recorded for cameras that change them. A roll with two lenses counts for both, so lens counts do not add up to the number of rolls; say so if it matters.
6. Lists: give the most useful handful, then offer more ("12 more, want them?"). `list_rolls` returns up to 200 per call; use `offset` for the rest rather than guessing.
7. If a figure is not available from the tools (for example cost of a single roll, or exposures-level detail), say so.

For "when did I last buy this, and what did it cost?" use `list_stock_movements` with the film and kind "purchase"; the newest is first.

## Corrections
To fix a past roll use the darkroom-log-roll skill's steps (`update_roll` after confirming). This skill does not write anything.

## Examples
- "How many rolls have I shot this year compared to last?" -> `get_stats` for the current year and report the year-to-date comparison.
- "Which films am I using more than last year?" -> `compare_years`, the rows with the largest `change`.
- "What's my best developing time for HP5 at 1600 in DD-X?" -> `get_dev_times` with those, report recent times and any reference time.
- "Which camera haven't I used for ages?" -> `get_camera_idle`, oldest last-used date first.
- "How often do I push film?" -> `get_period_stats`: `pushed` in the exposure breakdown, and the films in `off_box`.

<!-- shared-rules:start -->
## Rules that apply to every Darkroom task

- Use the Darkroom tools (the `darkroom` connector). Reads need no confirmation. **Before any write, say exactly what will be recorded and wait for a yes**, unless the person has just given every detail and asked you to go ahead.
- There are no delete tools. Never offer to delete anything; for removing or archiving records, point to the Darkroom app.
- Money is whole pence and lengths are whole millimetres in the tools. Say figures back in pounds and metres (1250 pence is £12.50; 30480 mm is 30.48 m). Never use floating point for either.
- Give films, cameras, lenses, developers, filters and formats by name. If a name does not match, call `list_reference_data` and offer the nearest choices; do not guess.
- Dates are ISO (`2026-11-24`). Work out "today", "yesterday" and "last Friday" from the current date, in the UK timezone, and state the date you used.
- A tool error is information. Tell the person what it says in plain words and suggest the next step. Do not retry the same call.
- If something cannot be done with these tools, say so plainly instead of approximating.
<!-- shared-rules:end -->
