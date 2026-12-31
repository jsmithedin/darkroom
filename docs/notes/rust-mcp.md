# The Rust MCP library with a real client

Checked 2026-12-31 with `rmcp` 3.17.1 and Claude Code 2.1.358, before the rest of the Rust backend was built.

**It works.** Claude Code connected with a personal access token, listed the tools and called `ping`. The server was then stopped and started again in the middle of the same Claude session, and the next call worked without reconnecting.

- **No sessions.** `/mcp` runs with `legacy_session_mode` off and answers in plain JSON. Clients on the 2026-07-28 protocol never had sessions; older ones (tested with 2025-06-18) accept a server that gives them no session id. Nothing in Darkroom sends messages to a client unprompted, so nothing is lost. A leftover `Mcp-Session-Id`, for example from the Python app, is ignored, so a deploy disconnects nobody.
- **Host and Origin are checked in our own layer** (`mcp/mod.rs`, `guard`), before the token. `rmcp` answers 403 for a wrong Host where the Python app answered 421.
- **The caller travels in the request.** `guard` puts the `Principal` in the HTTP request's extensions, and `rmcp` hands those to each tool.
- **A request that is dropped cancels its tool.** `rmcp` drops the tool's future, and an open transaction rolls back with it.
- `rmcp` logs several lines for every request at `info`, so the default log level for it is `warn`.

## Signing in without a token

Checked 2026-12-31 with Claude Code 2.1.358 and the finished OAuth server, with a fake Google in place of the real one.

**It works.** `claude mcp login`, with no header set, found the server from the 401 on `/mcp`, registered itself, and opened the consent page for `films:read films:write`. After sign-in and "Allow access" it traded the code for tokens and showed the server as connected. Its redirect address is `http://localhost:<port>/callback`, with a new port each time.

The sign-in cookies are always `Secure`, as before. Chrome accepts those from `http://localhost`; some other clients do not, so test a local server with Chrome.

## The finished tools

Checked 2026-12-31 with Claude Code 2.1.358 and a throwaway database. Claude recorded a purchase, read the stock back, and passed on the reason when giving away 50 rolls was refused. The purchase showed up in Activity.

- **One list for everything.** `backend/tests/api/tools.json` holds each tool's name, description and arguments. A test compares it with the server, so a change to a tool shows up in review.
- **A misspelt argument is refused by name.** The Python app ignored it, which could hide a filter that did nothing.
- **Every tool publishes the shape of its answer**, and the answers were checked against it.
