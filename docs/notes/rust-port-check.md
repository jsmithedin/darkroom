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

The wording of messages about malformed input differs and was left out of the comparison.
