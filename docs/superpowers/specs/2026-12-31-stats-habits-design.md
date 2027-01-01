# The last shadcn/ui pieces, and stats about how you shoot: design

Date: 2026-12-31. Status: approved in conversation. Issues: #190 (components), #148 (lens statistics).

## Why

Most of the app uses shadcn/ui now, but questions still open the browser's own pop-up, loading is a bare word that makes the page jump, and the phone's More menu is hand-built. Stats says how much was shot, not how: nothing on lenses, on pushing, or on how long the freezer will last.

**Goals:** one look for questions, loading and menus; "This year" answers which lenses, how often film is pushed, how the mix changes by month, and how long the stock lasts.

**Non-goals:** a third tab; a new look; any change to stored data; pairings of film and developer (nearly all one developer); places (the subject is free text); development times, time in the camera and spend, which have next to no data yet.

**Anti-goals:** a wall of equal lists; a library part that replaces something better: the film bars (boxes and links), the spool meter, the browser's own selects and date fields, and messages next to the button that caused them all stay.

## Approaches

1. **Two tabs as now, with more on "This year" (chosen by Jamie).** Everything about the period stays in one place.
2. A third tab for habits. More room, but splits lenses from cameras and leaves a thin tab.
3. Charts for everything. Lists with film boxes say more than bars of 1 to 8 rolls.

## Components (first pull request)

- **Questions:** shadcn's `AlertDialog`. `ConfirmButton` (ours) is a button that asks first, for deleting, revoking and clearing; `Confirm` is the question alone, for developing over a started entry. Cancel has the focus. The button that goes ahead names what it does.
- **Loading:** `Loading` (ours, from `Skeleton`) holds the space of the rows to come and still says "Loading…" to a screen reader. It does not pulse for someone who asked for less motion.
- **More:** opens in `Sheet`, which keeps the focus inside. The side rail on wide screens does not change. Icons come from Lucide.

## Stats (second pull request)

```
60 rolls in 2026, the same as at this point in 2025
[ Monthly | Running total ]   Split by: [ Nothing | Format | Type ]
  stacked bars; a month opens its rolls in History

Running low         In stock: 149 rolls
                      Black and white  89   about 21 months
                      Colour           56   about 7 years

Films               Cameras
                      longest since last used

Lenses              Pushed and pulled
  Planar 50     7     Pushed 12 · Box speed 47 · Pulled 1
  longest unused      Ilford HP5 at 1600, +2     6
```

- **Opens on "Last 12 months" from January to March**, so it is not empty at the start of a year. The rest of the year it opens on the calendar year. Either can still be chosen.
- **Split by** shows only with the monthly bars. It is one bar per month in shades of grey, always in the same order (35mm or black and white at the bottom), so a shade means the same thing in every period.
- **A month opens History** for the days of that month inside the period. A month without rolls does nothing. The same links are there for the keyboard and screen readers, with each month's count.
- **Lenses:** a roll with two lenses counts once for each. A roll with no lens recorded (a fixed lens) is not counted. Longest unused lists lenses that are not archived, as for cameras.
- **Pushed and pulled** compares the EI with the film's box speed, rounded to a tenth of a stop as in History. Films at another speed are listed by film and EI.
- **How long stock lasts** is the rolls in stock over the rolls of that type developed in the last 365 days. Types with nothing developed show no time. Film still on a bulk spool is not counted.
- **Past years** gains lenses and pushed or pulled, compared like the others.
- The server works out every figure, and Claude gets them too: more in `get_stats`, `get_period_stats` and `compare_years`, and two new tools, `get_lens_idle` and `get_stock_cover`.

## Left to the builder

Spacing, small wording, and the names in the API.
