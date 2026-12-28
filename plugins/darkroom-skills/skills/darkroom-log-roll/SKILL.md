---
name: darkroom-log-roll
description: Record film going into a camera and log developed rolls in Darkroom. Use when the person says they put or loaded a film in a camera ("I put HP5 in the Contax at 1600"), finished a roll, asks what is in their cameras or waiting to be developed, says they developed or processed a roll, or asks to log, add or correct a roll in the film log.
---

# Loading cameras and logging developed film

A log entry records a roll that has been developed: date, camera, lens, film, EI, developer, development time and notes. It also uses one roll of stock, unless the roll was recorded when it was loaded: loading is what took it from stock.

## Tools
- `list_loaded_rolls`: film in the cameras now (`finished_on` is null) and rolls waiting to be developed.
- `load_camera`: camera, film, ei, loaded_on (all required); format (default 35mm), source, notes, keep_current (true only if the roll already in the camera stays in use, in another film back), counts_against_stock (false for film that was already out of the recorded stock). Takes one roll from stock.
- `update_loaded_roll`: loaded_roll_id plus only the fields to change. Set finished_on when a roll comes out shot; list `finished_on` in `clear` to put it back in the camera.
- `log_roll`: dev_date, camera, film, ei, developer (all required); format (default 35mm), lenses (list of names in the order used, several if the lens was changed mid-roll; [] for a fixed-lens camera), dev_time_min, filter, subject, notes, source ("factory", or "bulk" for hand-rolled cassettes), counts_against_stock (default true; false for an old roll that must not be taken from stock), loaded_roll (the id from `list_loaded_rolls` if this roll was loaded in Darkroom, or "none").
- `update_roll`: roll_id plus only the fields to change, including source and counts_against_stock. To empty filter, subject, notes or dev_time_min, list it in `clear`.
- `add_dev_time_ref` (film, ei, developer, minutes, notes), `update_dev_time_ref` (ref_id, minutes, notes): save or change a reference time from a datasheet or chart, only when the person asks. Logged roll times are kept without this.
- `list_rolls`: find a roll (and the last one for a camera). `get_dev_times`: times used before for a film, EI and developer.
- `get_stock`, `record_purchase`, `record_stock_adjustment`: for stock problems.

## Loading a camera
1. Collect the camera, film, EI and date (default today). If the EI is not stated, offer the film's box speed. Take the format from the camera's last roll (`list_rolls`, limit 1).
2. Check `list_loaded_rolls` for a roll already in that camera. If there is one, say that it will be marked finished. Only offer keep_current if the person says it is staying in use.
3. Confirm in one line, then call `load_camera`. For film that went into the camera a while ago, ask whether the stock count already leaves it out (for example after a recount). Only then use counts_against_stock false, and say so.

"Loaded cassettes from the bulk spool" is not this: that is `record_bulk_load`, in the purchases skill.

## Steps for a developed roll
0. Call `list_loaded_rolls`. If the roll is there, take its camera, film, format and EI from it, and pass its id as loaded_roll. Notes and source come with it. If `log_roll` says the roll looks like a loaded one, ask the person whether it is, rather than choosing "none" yourself.
1. Gather the required details from what the person said. The required ones are the development date, camera, film, EI and developer. Ask for anything missing in one short question, not one at a time.
2. Fill gaps sensibly, and say what you filled in:
   - **Camera usual settings:** call `list_rolls` with that camera and limit 1. Offer its lenses and format, and the developer if the person did not give one.
   - **Fixed-lens cameras:** use lenses [].
   - **EI:** if not stated, offer the film's box speed from `list_reference_data` (films), but ask, since pushing and pulling is common.
   - **Development time:** if missing, call `get_dev_times` for the film, EI and developer and offer the most recent logged time or the reference time. Leave it blank if the person says they do not know; never invent one.
   - **Source:** use "bulk" only if the person says the cassette was hand-rolled from bulk.
   - **Stock:** if the person is backfilling an old roll, or says its film was never recorded as stock, set counts_against_stock to false and say so.
3. Confirm in one line: "Log Tri-X (35mm) in the FM2 with the 50mm, EI 800, HC-110 for 9 min, developed 2026-11-20?" Then call `log_roll`.
4. Report the result briefly (date, film, camera, and the stops over or under box speed if the tool returns it).

## If the write is refused for stock
The tool names the film and format that has none. Say so, and offer: record a purchase (ask for count and cost) or a recount if the freezer actually has the film (`record_stock_adjustment`, with the counted number). Do not retry the log until stock is fixed.

## Correcting a roll
Find it with `list_rolls` (date, film, camera, or text search), show the match, confirm the change, then `update_roll` with only the changed fields. `lenses` replaces the whole list, so send every lens that was used; [] clears it. There is no delete; point to the app. The same goes for a loaded roll: `update_loaded_roll` corrects it, and the app removes it (back to stock, or wasted).

## Examples
"I put HP5 in the Contax at 1600" -> get the format from its last roll, check what is in it now, confirm, then `load_camera`.

"Developed a roll of Tri-X yesterday, shot at 800 in the FM2, HC-110" -> work out yesterday's date, get the FM2's last roll for lenses and format, look up a time with `get_dev_times`, confirm, then `log_roll`.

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
