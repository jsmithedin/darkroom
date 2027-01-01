# Test prompts for the Darkroom skills

Run these against a **scratch database or a throwaway token**, not the live freezer, in a
client with the Darkroom connector. For each, check the skill is picked and the tool calls
and confirmation match. Record results in `docs/notes/claude-skills.md`.

## darkroom-stock
| Prompt | Expect |
|---|---|
| "What film have I got?" | `get_stock` (and `get_bulk_rolls`); total first, grouped by type, 35mm and 120 side by side |
| "Do I have any Tri-X in 120?" | `get_stock`; a count, or a clear no (mentions a spool if one exists) |
| "What should I reorder?" | `get_low_stock`; rolls left, rolls developed, days of stock; suggests loading cassettes when `on_bulk_spool` |
| "How much bulk film is left?" | `get_bulk_rolls`; metres left and exposures left |

## darkroom-purchase
| Prompt | Expect |
|---|---|
| "Bought 3 rolls of HP5 in 120 for £21" | one-line confirmation (cost 2100 pence), then `record_purchase` only after a yes |
| "Picked up 5 Portra 160" (no cost) | asks for the cost; asks the format if unclear |
| "Bought a roll of Cinestill 800T" (film not in the list) | offers `add_reference_item`, asks for type and box ISO, does not guess |
| "New 30.5 m spool of Fomapan 100, £28" | `create_bulk_roll` with length 30500 and cost 2800 after confirming a label |
| "Loaded 4 cassettes from Bulk 1" | `record_bulk_load`, 36 exposures unless told otherwise |
| "Gave away 2 rolls of FP4 35mm" | `record_given_away` with a positive count; relays any refusal |

## darkroom-log-roll
| Prompt | Expect |
|---|---|
| "I put HP5 in the Contax at 1600" | format from the camera's last roll; says any roll already in it will be marked finished; confirm, then `load_camera` |
| "What's in my cameras?" | `list_loaded_rolls`; in cameras first, then waiting to be developed |
| "Finished the roll in the FM2" | `list_loaded_rolls`, confirm, `update_loaded_roll` with today's date as finished_on |
| "Developed the HP5 from the Contax in Rodinal 1+50 today, 24 minutes" | finds it with `list_loaded_rolls`; `log_roll` with its id as loaded_roll; stock does not drop again |
| "Developed a roll of Tri-X yesterday, shot at 800 in the FM2, HC-110" | correct date for yesterday; camera's last roll used for lens and format; `get_dev_times` for a time; confirm, then `log_roll` |
| Same, but the film has no stock | tool error names the film and format; offers a purchase or recount; does not retry |
| "Log a roll" | asks for the missing required details in one message |
| "That last roll was actually EI 400" | `list_rolls`, shows the match, confirms, `update_roll` with only `ei` |
| "Delete that roll" | says there is no delete tool; points to the app |

## darkroom-logs-and-stats
| Prompt | Expect |
|---|---|
| "How many rolls this year compared to last?" | `get_stats`; year-to-date comparison with the date stated |
| "What did I spend on film in 2026?" | `get_spend`; pounds, and how cost per roll is worked out |
| "Which camera haven't I used for ages?" | `get_camera_idle`, oldest first |
| "Which lens do I use most?" | `get_period_stats`; says that only cameras with interchangeable lenses are counted |
| "How often do I push film?" | `get_period_stats`; rolls pushed, and which films at what EI |
| "Show my Tri-X rolls from October" | `list_rolls` with film and dates; a handful plus the total |
| "What's the cost of my last roll?" | says per-roll cost is not available, gives the yearly figure |

## darkroom-gear
| Prompt | Expect |
|---|---|
| "What cameras and lenses do I have?" | `get_inventory`; counts first, grouped by mount, lenses written as "50mm f/1.4" |
| "Which lenses fit my FM2?" | `get_inventory`; owned lenses with the camera's mount, or says the mount is not recorded |
| "I sold my Pentax MX" | confirms and says it will be archived, then `update_gear` with status sold |
| "Bought a Nikkor 105mm f/2.5" | asks only for the mount if unknown (optional), confirms, then `add_reference_item` with kind lenses |
