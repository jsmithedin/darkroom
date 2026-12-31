# Stats in two tabs: design

Date: 2026-12-28. Status: approved in conversation.

## Why

Stats counts rolls but does not say how the year is going, what changed, or what to buy. Jamie wants four things from it: how the year is going, how it compares with past years, which films and cameras get used, and what may be running low.

**Goals:** this year's tallies and stock on one tab; comparison with past years on another; a running-low list that also catches films used slowly but steadily.

**Non-goals:** lens statistics (#148), push and pull, favourite pairings, development times, places from the subject text, any change to stored data.

**Anti-goals:** comparing part of this year with all of an earlier one without saying so; panels with nothing useful in them; a wall of equal lists.

## Approaches

1. **Two tabs (chosen by Jamie).** Room for several past years. The change since last year is not beside each tally, so the first tab keeps a one-line comparison in its headline.
2. One page built around the four questions, with the change beside each tally. Everything in one place, but room for only one past year.
3. Today's page with changes and a running-low panel added. Least work, but keeps six equal lists and a spend table of zeros.

## Behaviour

### This year (opens first)

```
Stats            [ This year ]  [ Past years ]
                 This year | Last 12 months

60 rolls in 2026, 1 more than at this point in 2025
[ rolls per month | running total ]

Running low
  HP5 35mm           1 left, about 6 weeks
  Fomapan 100 35mm   none left, film on a bulk spool
In stock: 149 rolls    35mm 61 · 120 87 · 110 1
                       B&W 89 · Colour 56 · Slide 4

Films              Cameras
  Fomapan 100 11     Contax RX  11
  HP5          8     Bessa R2   11
  FP4          8     Bronica     9
                     Not used lately: ...
Format · Film type · Developer · Source   (one compact block)
```

- **Last 12 months** covers the 365 days ending today and compares with the 365 before. It keeps the tab useful in January. Stock and running low always describe today.
- The chart shows the chosen period only; past years are on the other tab.
- Films and cameras show the top eight, with "Show all" for the rest. Tapping one opens History filtered to it and the period.
- Running low shows "Nothing running low" when empty and links to Stock. Stock keeps its own panel, where purchases are recorded.
- Not used lately keeps today's five cameras.

### Past years

```
[ Up to 28 Dec | Whole year ]
                 2026   2025
Rolls              60     59
Films used         22     23
Cameras used       14     17

[ running total, one line per year | rolls per month ]

Films            2026   2025
  Fomapan 100      11      7   +4
  HP5               8      1   +7
  Kentmere 400      2      8   -6
Cameras, then format, film type, developer and source, the same way
Spend, only when a year has a price
```

- This year and up to four before it, newest first; years before the first logged roll are left out.
- **Up to today's date** is the default, so every year is counted to the same day. **Whole year** counts finished years in full and marks this year "so far". On 29 February, earlier years count to 28 February.
- The change column is this year against last year and sits straight after last year's, so older years come after it. Films and cameras are ordered by this year's count, then last year's, so ones no longer used stay visible.
- With only one year logged, the tab says there is nothing to compare yet.
- Spend moves here and is hidden while every purchase and spool is unpriced or priced at zero.

### Running low

A film and format is low when at least 3 rolls were developed in the last 365 days and the rolls left would last 90 days or less at that pace. Today the rule is 3 rolls in 90 days and 30 days left, which misses Fomapan 100 in 35mm: 7 used this year, none left. On today's data the new rule gives exactly HP5 35mm and Fomapan 100 35mm.

The rule is shared, so the Stock page's panel and "Low" tags and Claude's answers change with it. The cost: a new favourite shot heavily for a few weeks is flagged later than now.

## How it is built

- The server works out every figure; the page only displays them. "Today" uses the configured timezone, as now.
- `GET /api/stats` and Claude's `get_stats` keep working as they are. The 12-month period and the year comparison are additions, both available to Claude.
- The low-stock response keeps its shape; `window_days` becomes 365. The tool description and the `darkroom-stock` skill, which both state the old rule, are updated.
- No migration and no new dependency.
- Built from `main`, separate from the loaded-cameras pull request (#180). Loaded rolls are not counted as developed.

## My calls, open to correction

- The year picker goes: past years, including their developers and formats, are on Past years.
- The tab and its switches live in the address, so a reload or the back button returns to the same view.
- The look is unchanged: grey and white, colour only from film boxes. Year lines are told apart by shade and a label, not colour.
- Changes are shown as +4 or -6 in plain text, with no green or red, because fewer rolls is not a fault.
- On a phone, the comparison tables show this year, last year and the change; older years scroll sideways.

## Left to the builder

Spacing, exact wording of the small labels, and the names and shapes of the new API responses.
