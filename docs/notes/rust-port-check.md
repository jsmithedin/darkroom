# How the Rust backend was checked against the Python one

Done 2026-12-31, just before the Python code was removed. Both tools used here (an adapter that let the Python tests drive a running server, and a script that sent both servers the same requests) went with it; they are in the history of the pull request.

## The Python tests against the Rust server

458 passed. Six could not:

- 5 in `test_oauth_metadata` start the Python app themselves. The same cases are Rust tests.
- `test_openapi_declares_csv` looks for `/api/export/{table}.csv`, which is now listed as `/api/export/{file}`. The address people use is the same.

206 were skipped because they call Python functions or models directly. Their cases are Rust tests too.

## The same requests to both

507 answers compared, status, headers and body. 498 were the same. The other 9:

| Request | Python | Rust |
|---|---|---|
| A roll with the same lens twice | 422, blames the body | 422, names `lens_ids` |
| The two sign-in metadata documents | open to other sites' pages only if they say who they are | always open; nothing in them is private |
| Four unknown addresses under `/mcp` and `/.well-known` | 404 as plain text | 404 as JSON, like every other |
| `PUT /api/rolls`, `DELETE /api/health` | 404 | 405, with the methods that do work |

The wording of messages about malformed input differs and was left out of the comparison. A date must be written `YYYY-MM-DD`; Python also took `2026-01-05T00:00:00`.

## A rehearsal with real data

The newest backup was restored into a scratch copy of the live setup running the Python release, and the real deploy script moved it to Rust, with only GitHub's answers made up.

- Same row counts and stock, no downgrade. A browser session, a personal token and a Claude connection made under Python went on working, and the connection could renew itself.
- 21 answers saved under Python and asked for again: 19 were the same. Times may have fewer trailing zeros (`.594Z` for `.594000Z`). Stock movements with the same date and creation time (the 49 from the first import) now have a fixed order; Python left it to chance.
- A Rust release that never starts: the script went back to the kept Python build, with the same data and the roll logged under Rust.
- A Rust release that adds a migration and never starts: the script undid the migration and went back to the Rust release before it.
