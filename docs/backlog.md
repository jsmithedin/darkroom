# Darkroom backlog

Review of `main` at `4693d50`, 2026-12-23.

Each item is tracked as a GitHub issue, and the issues hold the plans and the current status. This file is the review as it stood; do not tick items off here.

**Size** (relative): **S** one small PR, **M** one plan-task-sized PR, **L** needs a short design first.
**Evidence:** *reproduced* means it was run and seen; *code* means read in the source, not run.

## Suggested order

1. **B1** rollback, then **#104** and **O1** (backups).
2. **B2** and **F1** (never lose a half-typed roll).
3. **H1** and **H2** (unblock the dependency PRs; test what ships).
4. **B3** and **B4** (old records unreachable), **B5** and **B6**.
5. **F2** and **F3** (faster, safer logging), then the security items.

## Bugs

### B1. Rollback fails after any release with a migration (high, M, reproduced) · #119
The container runs `alembic upgrade head && uvicorn`. After a new version migrates the database and fails its health check, the previous version stops with `Can't locate revision identified by '0013'`, so the app stays down until fixed by hand.
**Fix:** before switching back, have `deployer.py` run `alembic downgrade <previous head>` using the new image (all migrations have downgrades). Note that `0013`'s downgrade keeps only the first lens; restoring the pre-deploy dump is the alternative. Cover it in `backend/tests/ops/`.

### B2. A failed `/api/me` takes over the app and loses the draft (high, S, reproduced) · #120
`AppShell.tsx` shows "Redirecting to sign in…" for any error, but only a 401 redirects. A 500 leaves it there. A failed refetch when you switch back to the app unmounts the page, and the typed roll is gone even after recovery.
**Fix:** treat only 401 as signed out; keep rendering while `me.data` exists; otherwise show the error with a retry.

### B3. "Show more" breaks past 200 rolls (medium, S, reproduced) · #121
`RecentRolls.tsx` grows `limit` by 20; the API caps it at 200. The next click gets a 422 and the list empties. At about 60 rolls a year from 117 at import, this arrives around spring 2028. Each click also changes the query key with no placeholder data, so the list should flash to "Loading…" (code).
**Fix:** `useInfiniteQuery` with `offset`.

### B4. Stock entries older than the latest 20 cannot be viewed, edited or deleted (medium, S, code) · #122
`Purchases.tsx` calls `useMovements(20)` with no paging. The API already has `offset` and filters.

### B5. Activity and deletes do not match what is promised (medium, S, code) · #123
The Activity page says it lists changes made "through the MCP connector or a token", but only MCP tools call `record_audit`; REST writes with a token are not recorded. A write token can also `DELETE` over REST, although the spec says deletes are UI-only.
**Fix:** require a browser session on the `DELETE` routes, and either audit token writes or correct the page text.

### B6. MCP cannot set some roll fields (medium, S, code and live tool schema) · #124
`log_roll` and `update_roll` have no `counts_against_stock`, and `update_roll` has no `source`. Backfilling an old roll through Claude uses up stock, or is refused. Filter, notes and dev time cannot be cleared either.

### B7. Dev times and Activity pages have unstyled, small buttons (low, S, code) · #125
Several buttons in `DevTimes.tsx` and `Audit.tsx` have no class, so they miss the theme and the 44px rule. Both pages use `h2` as the title. `touch.test.tsx` does not cover them.

### B8. `GET /%00` returns 500 (low, S, reproduced) · #126
`spa.py` passes the path to `resolve()`. Return 404.

### B9. Some Google sign-in failures show a bare 500 (low, S, code) · #126
The callback only catches `LoginError`; token exchange, JWKS and discovery errors pass through.

### B10. Flagged stocktake rows are not highlighted (low, S, code) · #125
`Stocktake.tsx` sets `class="flagged"`, but `global.css` has no such rule.

## Security

### S1. No way to see or revoke connected apps (medium, M, code) · #127
OAuth grants can only be revoked by the client. Refresh tokens renew for 30 days on every use with no overall limit. Add a "Connected apps" list with Revoke to Settings.

### S2. Removing an email from `ALLOWED_EMAILS` does not remove access (medium, S, code) · #128
The list is checked only at sign-in. Existing sessions (up to 90 days), tokens and OAuth grants keep working. Check it when verifying each credential.

### S3. Public client registration grows without limit (medium, M, code) · #129
Anyone can register 20 clients a minute, up to 16 KB each, and nothing is purged. The limit is global, so the same traffic blocks your own connector. Expired sessions, codes and tokens are never deleted either.
**Fix:** a daily purge, a cap on unused clients and a per-IP rate limit at Cloudflare.

### S4. The app starts with the default session secret (low, S, code) · #130
`SESSION_SECRET` defaults to `change-me`, also in `.env.example`. Refuse to start with it on an `https` base URL.

### S5. No security headers outside the consent page (low, S, code) · #130
Add `frame-ancestors`/CSP, `nosniff`, `Referrer-Policy` and HSTS.

### S6. Supply chain (low, S) · #131
No code scanning (CodeQL is free for public repos). The `Dockerfile` copies `uv:latest`, and the NUC builds its own image, so it can differ from the one CI tested.

## Operations

### #104. Off-host backups (already an open issue)
The most important operational gap: the database and its dumps share one disk.

### O1. A failing nightly backup is silent (medium, S, code) · #132
`run.sh` logs `FAILED` and carries on; the health check looks only at `app` and `db`. Alert when the newest dump is older than about 36 hours. Worth doing before #104.

### O2. The disk will slowly fill (low, S, code) · #133
Deploys never prune old images or build cache, and `compose.yaml` has no log rotation.

### O3. Nothing notices if the NUC itself is off (low, S) · #134
Already noted in `ops/deploy/README.md`: add an outside uptime check.

## Housekeeping

- **H1 (#135). PR #117 fails CI (S, seen in the CI log).** The newer SQLAlchemy types make mypy reject the reassignment of `rows` at `services/stats.py:220`. Rename the variable. PRs #118, #115 and #103 had passing checks.
- **H2 (#136). Tests do not run on the Python that ships (S, seen in the CI log).** CI tests on 3.14.4 (the runner's system Python) and the image is 3.12; PR #115 would make it 3.13. Add a `.python-version` that CI, local runs and the `Dockerfile` share.
- **H3 (#137). Stale docs (S).** README says OAuth with real Claude clients is untested (`docs/notes/claude-skills.md` says it worked) and describes three CI jobs on a private repo. `repo-protection-and-testing.md` describes a self-hosted deploy workflow that does not exist, and `CLAUDE.md` still mentions a light theme.
- **H4 (#137). `frontend/tsconfig.tsbuildinfo` is committed (S).** Remove and ignore it.
- **H5 (#138). No licence file (S).** The public repo invites people to install its skills.
- **H6 (#139). Retire the sheet importer (M). Done 2026-12-31.** It was a one-off: about 1,500 lines of code and 1,100 of tests.
- **H7 (#140). No frontend linter (S).** Add ESLint with the React hooks rules.

## Features

In rough order of value for effort.

| ID | Issue | Feature | Size | Notes |
|---|---|---|---|---|
| F1 | #141 | Keep the log-form draft across reloads, sign-in redirects and tab kills | S | Save to `localStorage`. Protects against phone tab eviction. |
| F2 | #142 | Suggest a dev time on the log form | S | Show the last logged and reference times for the film, EI and developer; tap to use. `GET /api/dev-times` already does the work, and the Claude skill already uses it. |
| F3 | #143 | Show stock while logging | S | In-stock films first with counts, so you are warned before the 409. |
| F4 | #144 | Roll history page with search and filters | M | The API and MCP already filter by date, film, camera, developer, source and text; the UI only lists recent rolls. |
| F5 | #145 | Phone navigation | S–M | Nine links in a sideways-scrolling bar. A bottom bar with Log, Stock, Dashboard and More. |
| F6 | #146 | Readable roll export | S | One CSV with names, not UUIDs, shaped like the old Tracker tab. |
| F7 | #147 | Lens picker ordered by the camera's mount | S | Mounts are already recorded. Keep other lenses available for adapters. |
| F8 | #148 | Lens statistics | S | A lens breakdown on the dashboard and "lenses not used lately", as for cameras. |
| F9 | #149 | MCP gaps | S–M | List stock movements ("when did I last buy this?"), page `list_rolls` past 200, add dev-time references. |
| F10 | #150 | "Loaded in camera" (done 2026-12-28) | M–L | Film leaves stock when it is loaded; the entry is finished at development. See `docs/superpowers/specs/2026-12-28-loaded-cameras-design.md`. |
| F11 | #151 | Development timer | M | Starts from the suggested time, with agitation prompts, and logs the roll when done. |
| F12 | #152 | Negative and scan references | S–M | Sleeve or binder number and a scan link per roll, so negatives can be found again. |
| F13 | #153 | Chemistry tracking | L | Bottles and kits: opened date, rolls processed, remaining capacity, processing cost in cost per roll. |
| F14 | #154 | Offline logging | L | There is no service worker. Queue rolls when there is no signal; do F1 first. |

## Not covered

No load or browser testing, no penetration test against the live site, no check of the NUC's configuration or Cloudflare rules, and only a light look at the one-off importer.
