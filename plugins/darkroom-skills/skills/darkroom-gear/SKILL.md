---
name: darkroom-gear
description: Answer questions about the cameras and lenses the person owns and keep that inventory up to date in Darkroom. Use when they ask what cameras or lenses they have, what fits a mount, or say they bought, sold, gave away or broke a camera or lens.
---

# Camera and lens inventory

## Tools
- `get_inventory`: cameras and lenses by status (`owned` by default; also `sold`, `given_away`, `broken` or `all`), sorted by mount then name. Lenses carry `focal_min_mm`, `focal_max_mm` (null for a prime) and `max_aperture`.
- `add_reference_item`: add a camera or lens you now own (kind cameras or lenses; optional mount, notes, and for a lens the focal length and maximum aperture).
- `update_gear`: change one camera or lens: status, name, mount, notes, and for a lens the focal length and maximum aperture. Pass only what changes.
- `list_reference_data`: check names, including archived gear (`include_archived`).

## How to answer
1. For "what have I got?", call `get_inventory` and give the counts first ("5 cameras, 9 lenses"), then group by mount. Write lenses as photographers do: "50mm f/1.4", "28-85mm f/3.5".
2. For "what fits my FM2?", find the camera's mount and list the owned lenses with the same mount. If the camera has no mount recorded, say so and offer to set it.
3. Archived gear marked owned is still owned (kept but not used for logging). Say so if it comes up.

## Changes
- **Bought:** collect the name, mount and, for a lens, focal length and maximum aperture. Ask only for what is missing; the mount and lens details are optional, so do not insist. Confirm, then `add_reference_item`.
- **Sold, given away or broken:** confirm, then `update_gear` with that status. Tell the person it will also be archived, so it leaves the list used for logging rolls but stays on old rolls.
- **Got it back or fixed it:** `update_gear` with status `owned`, which unarchives it.
- Names: if a name does not match, call `list_reference_data` with `include_archived` true (sold gear is archived) and offer the nearest choices.
- Clearing a field (for example removing a mount) cannot be done with the tools; point to the Inventory or Reference page in the app.

## Example
"I sold my Pentax MX" -> confirm "Mark Pentax MX as sold (it will be archived)?", then `update_gear` with kind cameras, item "Pentax MX", status sold.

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
