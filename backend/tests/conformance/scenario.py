"""One fixed story that uses every route and every tool, and what a backend answered.

Ids, tokens and times are replaced by labels, so two backends that behave the same give the same
answers. For a malformed request only the status and the field are kept: the wording comes from
the framework.
"""

import base64
import csv
import hashlib
import json
import re
from contextlib import suppress
from typing import Any
from urllib.parse import parse_qs, urlparse

import httpx

PUBLIC = "https://film.jamielab.uk"
ORIGIN = {"Origin": PUBLIC}
KEPT = (
    "allow",
    "cache-control",
    "content-disposition",
    "content-security-policy",
    "content-type",
    "location",
    "pragma",
    "referrer-policy",
    "retry-after",
    "strict-transport-security",
    "www-authenticate",
    "x-content-type-options",
)
CORS = "access-control-"
UUID = re.compile(r"[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}")
TIME = re.compile(r"\d{4}-\d\d-\d\d[T ]\d\d:\d\d:\d\d(?:\.\d+)?(Z|\+00:00)?")
SECRET = re.compile(r"(dr[kor]_)([\w-]{20,}|[\w-]{4}(?=\"))")
OPAQUE = re.compile(r"\b(state|code|transaction)(=|\" value=\")[\w.%-]{20,}")
NOWHERE = "00000000-0000-4000-8000-000000000000"
VERIFIER = "v" * 64


class Transport(httpx.BaseTransport):
    def __init__(self, address: str) -> None:
        self._target = httpx.URL(address)
        self._inner = httpx.HTTPTransport()

    def handle_request(self, request: httpx.Request) -> httpx.Response:
        url = request.url.copy_with(scheme="http", host=self._target.host, port=self._target.port)
        onward = httpx.Request(request.method, url, headers=request.headers, stream=request.stream)
        return self._inner.handle_request(onward)

# A refusal worded by the library that read the arguments, not by us.
MALFORMED = re.compile("validation error|unknown variant|Field required|Input should be")


class Story:
    def __init__(self, address: str) -> None:
        self.address = address
        self.answers: dict[str, Any] = {}
        self._labels: dict[str, str] = {}
        self.known: dict[str, str] = {}  # other values to label
        self.browser = httpx.Client(transport=Transport(address), base_url=PUBLIC)
        self.anyone = httpx.Client(transport=Transport(address), base_url=PUBLIC)
        self.reader, self.writer = self.anyone, self.anyone
        self._mcp: dict[int, dict[str, str]] = {}

    def google(self, email: str = "me@example.com", verified: bool = True, fail: bool = False):  # type: ignore[no-untyped-def]
        body = {"sub": "sub-1", "email": email, "email_verified": verified, "name": "Me"}
        httpx.post(f"{self.address}/api/_test/oidc", json=body | {"fail": fail}).raise_for_status()

    def clean(self, text: str) -> str:
        def label(found: re.Match[str]) -> str:
            return self._labels.setdefault(found[0], f"<id {len(self._labels) + 1}>")

        for value, name in self.known.items():
            text = text.replace(value, name)
        text = SECRET.sub(r"\1<secret>", UUID.sub(label, text))
        return OPAQUE.sub(r"\1\2<opaque>", TIME.sub(r"<time\1>", text))

    def note(self, name: str, answer: httpx.Response) -> httpx.Response:
        name = self.clean(name)
        while name in self.answers:
            name += " (again)"
        kept = {
            k: self.clean(v) for k, v in answer.headers.items() if k in KEPT or k.startswith(CORS)
        }
        if policy := kept.get("content-security-policy"):
            rules = {rule.strip() for rule in policy.split(";")} - {"object-src 'none'"}
            kept["content-security-policy"] = "; ".join(sorted(rules))
        body: Any = answer.text
        if "json" in answer.headers.get("content-type", ""):
            body = json.loads(self.clean(answer.text))
            if answer.status_code == 422 and isinstance(body.get("detail"), list):
                named = [part for part in body["detail"][0]["loc"] if not str(part).isdigit()]
                # Rust names the field in the message where Python names it in the path, and the
                # app only shows the message.
                loose = "stock" in name or "null" in name
                body = {"refused": named[: 1 if loose else 2]}
            for opaque in ("csrf_token", "client_id_issued_at", "prefix"):
                if isinstance(body, dict) and opaque in body:
                    body[opaque] = f"<{type(body[opaque]).__name__}>"
        elif "csv" in answer.headers.get("content-type", ""):
            head, *rows = csv.reader(self.clean(answer.text).splitlines())
            body = {"head": head, "rows": len(rows), "text": self.clean(answer.text)}
            if len(rows) > 1:  # rows are in id order, which is random
                body["text"] = "several"
        else:
            body = re.sub(r"\s*\n\s*|(?<=>)\s+(?=<)", "", self.clean(body))
        self.answers[name] = {"status": answer.status_code, "headers": kept, "body": body}
        return answer

    def __call__(self, name: str, method: str, path: str, **sent: Any) -> Any:
        """A signed-in browser's request."""
        answer = self.note(
            f"{name}: {method} {path.split('?')[0]}", self.browser.request(method, path, **sent)
        )
        try:
            return answer.json()
        except ValueError:
            return None

    def as_(self, who: httpx.Client, name: str, method: str, path: str, **sent: Any) -> Any:
        answer = self.note(
            f"{name}: {method} {path.split('?')[0]}", who.request(method, path, **sent)
        )
        return answer

    def rpc(self, who: httpx.Client, method: str, params: dict[str, Any]) -> Any:
        headers = {"Accept": "application/json, text/event-stream"}
        if id(who) not in self._mcp:
            hello = {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "story", "version": "0"},
            }
            self._mcp[id(who)] = {}
            message = {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": hello}
            answer = who.post("/mcp", json=message, headers=headers)
            if session := answer.headers.get("mcp-session-id"):
                self._mcp[id(who)] = {"mcp-session-id": session}
        message = {"jsonrpc": "2.0", "id": 2, "method": method, "params": params}
        answer = who.post("/mcp", json=message, headers=headers | self._mcp[id(who)])
        text = answer.text
        if "event-stream" in answer.headers["content-type"]:
            text = [ln[5:] for ln in text.splitlines() if ln.startswith("data:")][-1]
        return json.loads(text)

    def tool(
        self, name: str, /, who: httpx.Client | None = None, note: str = "", **args: Any
    ) -> Any:
        """Call a tool with the write token, and keep its whole result."""
        answer = self.rpc(who or self.writer, "tools/call", {"name": name, "arguments": args})
        result = answer.get("result", answer)
        label = f"tool {name}{' ' + note if note else ''}"
        while label in self.answers:
            label += " (again)"
        kept = json.loads(self.clean(json.dumps(result)))
        for block in kept.get("content", []):
            with suppress(ValueError):
                block["text"] = json.loads(block["text"])  # layout does not matter
            if kept.get("isError") and MALFORMED.search(str(block["text"])):
                block["text"] = "malformed"
        self.answers[label] = kept
        return result.get("structuredContent")


def play(address: str) -> dict[str, Any]:
    s = Story(address)
    try:
        chapters(s)
    except Exception as error:  # a server that is not finished yet
        print(f"{address} stopped after {len(s.answers)} answers: {error!r}")
        for chapter in (oauth, pages, signing_out):  # these need nothing from the others
            try:
                chapter(s)
            except Exception as error:
                print(f"{address} stopped in {chapter.__name__}: {error!r}")
    return s.answers


def chapters(s: Story) -> None:
    signing_in(s)
    gear = reference(s)
    settings(s)
    spools = stock(s, gear)
    rolls(s, gear)
    loaded(s, gear)
    dev_times(s, gear)
    tools(s, gear, spools)
    figures(s)
    exports(s)
    oauth(s)
    pages(s)
    signing_out(s)


def signing_in(s: Story) -> None:
    s.google()
    for path in ("/api/me", "/api/rolls", "/api/tokens", "/api/openapi.json", "/api/docs"):
        s.as_(s.anyone, "not signed in", "GET", path)
    s.as_(s.anyone, "not signed in", "POST", "/api/films", json={})
    s.google(fail=True)
    s.as_(s.anyone, "google is down", "GET", "/api/auth/login")
    s.google()
    s.as_(s.anyone, "no transaction", "GET", "/api/auth/callback?code=c&state=s")
    s.as_(s.anyone, "login", "GET", "/api/auth/login")
    s.as_(s.anyone, "wrong state", "GET", "/api/auth/callback?code=c&state=wrong")
    s.anyone.get("/api/auth/login")
    s.as_(s.anyone, "google says no", "GET", "/api/auth/callback?error=access_denied")
    for name, change in (
        ("a stranger", {"email": "eve@example.com"}),
        ("unverified", {"verified": False}),
    ):
        s.google(**change)  # type: ignore[arg-type]
        login = s.anyone.get("/api/auth/login")
        state = parse_qs(urlparse(login.headers["location"]).query)["state"][0]
        s.as_(s.anyone, name, "GET", f"/api/auth/callback?code=c&state={state}")
    s.google()
    sign_in(s)
    s("signed in without csrf", "POST", "/api/developers", json={"name": "x"}, headers=ORIGIN)
    s("signed in without origin", "POST", "/api/developers", json={"name": "x"})
    csrf = s("me", "GET", "/api/me")["csrf_token"]
    bad = {"Origin": "https://evil.example", "X-CSRF-Token": csrf}
    s("wrong origin", "POST", "/api/developers", json={"name": "x"}, headers=bad)
    s.browser.headers.update(ORIGIN | {"X-CSRF-Token": csrf})
    s.google()

    def token(name: str, *scopes: str) -> httpx.Client:
        raw = s(name, "POST", "/api/tokens", json={"name": name, "scopes": list(scopes)})["token"]
        headers = {"Authorization": f"Bearer {raw}"}
        return httpx.Client(transport=Transport(s.address), base_url=PUBLIC, headers=headers)

    s.reader, s.writer = token("reader", "films:read"), token("writer", "films:write")
    for name, body in {
        "no scope": {"name": "t", "scopes": []},
        "unknown scope": {"name": "t", "scopes": ["films:admin"]},
        "no name": {"name": "", "scopes": ["films:read"]},
        "in the past": {
            "name": "t",
            "scopes": ["films:read"],
            "expires_at": "2020-01-01T00:00:00Z",
        },
        "no time zone": {
            "name": "t",
            "scopes": ["films:read"],
            "expires_at": "2099-01-01T00:00:00",
        },
    }.items():
        s(f"token with {name}", "POST", "/api/tokens", json=body)
    until = {"name": "t", "scopes": ["films:read"], "expires_at": "2099-01-01T01:00:00+01:00"}
    extra = s("token with an end", "POST", "/api/tokens", json=until)
    s("tokens", "GET", "/api/tokens")
    s("revoke", "DELETE", f"/api/tokens/{extra['id']}")
    s("revoke again", "DELETE", f"/api/tokens/{extra['id']}")
    s("revoke unknown", "DELETE", f"/api/tokens/{NOWHERE}")
    s("revoke nonsense", "DELETE", "/api/tokens/nonsense")
    for who, path in (
        (s.reader, "/api/tokens"),
        (s.writer, "/api/connections"),
    ):
        s.as_(who, "with a token", "GET", path)
    s.as_(s.reader, "read token", "POST", "/api/developers", json={"name": "x"})
    s.as_(s.writer, "write token", "DELETE", f"/api/rolls/{NOWHERE}")
    junk = {"Authorization": "Bearer drk_junk"}
    s("junk token beside a cookie", "GET", "/api/rolls", headers=junk)


def sign_in(s: Story) -> None:
    login = s.note("sign in", s.browser.get("/api/auth/login"))
    state = parse_qs(urlparse(login.headers["location"]).query)["state"][0]
    done = s.browser.get(f"/api/auth/callback?code=c&state={state}")
    s.note("signed in", done)
    cookies = [re.sub(r"=[^;]*", "=…", c, count=1) for c in done.headers.get_list("set-cookie")]
    s.answers["cookies"] = sorted(
        re.sub(r"(?i)expires=[^;]*", "expires", c).lower() for c in cookies
    )


def reference(s: Story) -> dict[str, str]:
    g = {f["name"]: f["id"] for f in s("seeded", "GET", "/api/formats")}

    def add(key: str, kind: str, **body: Any) -> None:
        g[key] = s(f"add {key}", "POST", f"/api/{kind}", json=body)["id"]

    add("fm2", "cameras", name="  Nikon FM2 ", mount="Nikon F", notes="my first")
    add("xa", "cameras", name="Olympus XA", fixed_lens=True)
    add("gone", "cameras", name="Zenit", status="sold")
    add("50", "lenses", name="50mm f/1.8", mount="Nikon F", focal_min_mm=50, max_aperture="1.8")
    add("zoom", "lenses", name="Zoom", focal_min_mm="35", focal_max_mm=70, max_aperture=3.5)
    add("trix", "films", name="Tri-X", type="bw", box_iso="400")
    add("portra", "films", name="Portra", type="colour", box_iso=160)
    add("hp5", "films", name="HP5", type="bw", box_iso=400)
    add("hc110", "developers", name="HC-110")
    add("rodinal", "developers", name="Rodinal")
    add("yellow", "filters", name="Yellow")
    add("4x5", "formats", name="4x5")
    for name, path, body in (
        ("duplicate", "films", {"name": "TRI-X", "type": "bw", "box_iso": 400}),
        ("no name", "films", {"name": "  ", "type": "bw", "box_iso": 400}),
        ("long name", "filters", {"name": "x" * 101}),
        ("bad type", "films", {"name": "x", "type": "sepia", "box_iso": 400}),
        ("bad iso", "films", {"name": "x", "type": "bw", "box_iso": 0}),
        ("extra field", "developers", {"name": "x", "colour": "red"}),
        ("backwards zoom", "lenses", {"name": "x", "focal_min_mm": 70, "focal_max_mm": 35}),
        ("max without min", "lenses", {"name": "x", "focal_max_mm": 35}),
        ("bad aperture", "lenses", {"name": "x", "max_aperture": "1.85"}),
        ("bad status", "cameras", {"name": "x", "status": "lost"}),
        ("not an object", "cameras", []),
    ):
        s(name, "POST", f"/api/{path}", json=body)
    s(
        "not json",
        "POST",
        "/api/cameras",
        content=b"{",
        headers={"Content-Type": "application/json"},
    )
    for kind, item, body in (
        ("cameras", "fm2", {"name": "Nikon FM2n", "notes": None}),
        ("cameras", "fm2", {"name": None, "fixed_lens": None, "status": None}),
        ("cameras", "fm2", {}),
        ("cameras", "fm2", {"name": "olympus xa"}),
        ("cameras", "xa", {"status": "broken"}),
        ("cameras", "xa", {"status": "owned"}),
        ("lenses", "zoom", {"focal_max_mm": 20}),
        ("lenses", "zoom", {"focal_max_mm": None, "max_aperture": None}),
        ("films", "hp5", {"box_iso": 400, "name": "HP5 Plus"}),
        ("developers", "rodinal", {"name": "R09"}),
        ("filters", "yellow", {"name": "Yellow 8"}),
        ("formats", "4x5", {"name": "5x4"}),
    ):
        s(f"change {item} {sorted(body)}", "PATCH", f"/api/{kind}/{g[item]}", json=body)
    s("change unknown", "PATCH", f"/api/films/{NOWHERE}", json={"name": "x"})
    for kind, item in (
        ("cameras", "fm2"),
        ("lenses", "zoom"),
        ("developers", "rodinal"),
        ("filters", "yellow"),
        ("films", "hp5"),
        ("formats", "4x5"),
    ):
        s(f"archive {item}", "POST", f"/api/{kind}/{g[item]}/archive")
        s(f"archive {item} again", "POST", f"/api/{kind}/{g[item]}/archive")
        s("without archived", "GET", f"/api/{kind}")
        s("with archived", "GET", f"/api/{kind}?include_archived=true")
        if item != "4x5":
            s(f"unarchive {item}", "POST", f"/api/{kind}/{g[item]}/unarchive")
    s("unarchive a sold camera", "POST", f"/api/cameras/{g['gone']}/unarchive")
    s("archive unknown", "POST", f"/api/films/{NOWHERE}/archive")
    for status in ("owned", "sold", "broken", "given_away", "all", "lost"):
        s(f"inventory {status}", "GET", f"/api/inventory?status={status}")
    s.as_(s.writer, "by token", "POST", "/api/filters", json={"name": "Red"})
    return g


def settings(s: Story) -> None:
    s("defaults", "GET", "/api/settings")
    for body in (
        {"leader_mm": "300"},
        {"leader_mm": 0},
        {"leader_mm": 1.5},
        {"timezone": "Mars/Base"},
        {"timezone": "America/New_York"},
        {"timezone": None},
        {"frame_pitch_mm": 38, "leader_mm": 250, "timezone": "Europe/London"},
        {},
        {"nope": 1},
    ):
        s(f"settings {json.dumps(body)}", "PATCH", "/api/settings", json=body)


def stock(s: Story, g: dict[str, str]) -> dict[str, str]:
    def move(name: str, **body: Any) -> str:
        return str((s(name, "POST", "/api/stock-movements", json=body) or {}).get("id"))

    pair = {"film_id": g["trix"], "format_id": g["35mm"]}
    portra = {"film_id": g["portra"], "format_id": g["120"]}
    day = {"occurred_on": "2026-02-01"}
    spools = {}
    for key, body in {
        "priced": {
            "label": "Bulk 1",
            "film_id": g["trix"],
            "length_mm": 30_480,
            "cost_pence": 6999,
            "supplier": "Shop",
            "bought_on": "2026-01-15",
        },
        "unpriced": {
            "label": "Bulk 2",
            "film_id": g["hp5"],
            "length_mm": 17_000,
            "used_before_mm": 5000,
            "notes": "found",
        },
    }.items():
        spools[key] = s(f"add {key} spool", "POST", "/api/bulk-rolls", json=body)["id"]
    s(
        "same label",
        "POST",
        "/api/bulk-rolls",
        json={"label": "BULK 1", "film_id": g["trix"], "length_mm": 1},
    )
    s(
        "unknown film",
        "POST",
        "/api/bulk-rolls",
        json={"label": "x", "film_id": NOWHERE, "length_mm": 1},
    )
    s(
        "no length",
        "POST",
        "/api/bulk-rolls",
        json={"label": "x", "film_id": g["trix"], "length_mm": 0},
    )

    opening = move("opening", kind="opening", **pair, **day, rolls=10)
    bought = move(
        "purchase",
        kind="purchase",
        **pair,
        **day,
        rolls="5",
        cost_pence=4250,
        supplier="Shop",
        notes="sale",
    )
    move("purchase", kind="purchase", **portra, **day, rolls=5, cost_pence=0)
    load = move(
        "load",
        kind="bulk_load",
        bulk_roll_id=spools["priced"],
        **day,
        rolls=4,
        exposures_per_cassette=36,
    )
    given = move("give away", kind="given_away", **pair, **day, rolls=-1)
    for name, body in {
        "give away too many": {"kind": "given_away", **portra, **day, "rolls": -50},
        "give away a plus": {"kind": "given_away", **pair, **day, "rolls": 1},
        "purchase without price": {"kind": "purchase", **pair, **day, "rolls": 1},
        "unknown kind": {"kind": "theft", **pair, **day, "rolls": 1},
        "no kind": {**pair, **day, "rolls": 1},
        "adjustment as a movement": {"kind": "adjustment", **pair, **day, "rolls": 1},
        "unknown film": {
            "kind": "opening",
            "film_id": NOWHERE,
            "format_id": g["35mm"],
            **day,
            "rolls": 1,
        },
        "unknown format": {
            "kind": "opening",
            "film_id": g["trix"],
            "format_id": NOWHERE,
            **day,
            "rolls": 1,
        },
        "unknown spool": {
            "kind": "bulk_load",
            "bulk_roll_id": NOWHERE,
            **day,
            "rolls": 1,
            "exposures_per_cassette": 36,
        },
        "too many": {"kind": "opening", **pair, **day, "rolls": 10_001},
        "bad date": {"kind": "opening", **pair, "occurred_on": "2026-02-30", "rolls": 1},
        "a field of another kind": {"kind": "opening", **pair, **day, "rolls": 1, "supplier": "x"},
    }.items():
        move(name, **body)
    for name, item, body in (
        ("dearer", bought, {"cost_pence": 4500, "supplier": None}),
        ("fewer", bought, {"rolls": 4}),
        ("null price", bought, {"cost_pence": None}),
        ("far fewer", opening, {"rolls": 1, "occurred_on": "2026-02-02"}),
        ("other film", given, {"film_id": g["portra"]}),
        ("wrong sign", given, {"rolls": 2}),
        ("wrong field", opening, {"supplier": "x"}),
        ("reload", load, {"rolls": 3, "exposures_per_cassette": 24}),
        ("reload film", load, {"film_id": g["portra"]}),
        ("nothing", load, {}),
        ("notes", load, {"notes": "x"}),
    ):
        s(f"edit: {name}", "PATCH", f"/api/stock-movements/{item}", json=body)
    s("edit unknown", "PATCH", f"/api/stock-movements/{NOWHERE}", json={"notes": "x"})
    s("stock", "GET", "/api/stock")
    s("stock with zeros", "GET", "/api/stock?include_zero=true")
    adjust = s(
        "recount",
        "POST",
        "/api/stock-adjustments",
        json={**pair, **day, "counted": 12, "notes": "n"},
    )
    s("recount the same", "POST", "/api/stock-adjustments", json={**pair, **day, "counted": 12})
    s("recount nothing", "POST", "/api/stock-adjustments", json={**pair, **day, "counted": -1})
    s(
        "recount unknown",
        "POST",
        "/api/stock-adjustments",
        json={"film_id": NOWHERE, "format_id": g["120"], **day, "counted": 1},
    )
    s("edit a recount", "PATCH", f"/api/stock-movements/{adjust['id']}", json={"rolls": 1})
    s(
        "edit a recount's notes",
        "PATCH",
        f"/api/stock-movements/{adjust['id']}",
        json={"notes": None},
    )
    count = {"batch_id": "11111111-1111-4111-8111-111111111111", **day, "notes": "shelf"}
    counts = [{**pair, "counted": 11, "expected": 12}, {**portra, "counted": 5, "expected": 5}]
    s("stocktake", "POST", "/api/stocktakes", json={**count, "counts": counts})
    s("stocktake again", "POST", "/api/stocktakes", json={**count, "counts": counts})
    late = {**count, "batch_id": NOWHERE, "counts": counts}
    s("stocktake too late", "POST", "/api/stocktakes", json=late)
    s(
        "stocktake twice the same",
        "POST",
        "/api/stocktakes",
        json={**late, "counts": counts[:1] * 2},
    )
    s("stocktake of nothing", "POST", "/api/stocktakes", json={**late, "counts": []})
    unknown = [{"film_id": NOWHERE, "format_id": g["120"], "counted": 1, "expected": 0}]
    s("stocktake of unknown film", "POST", "/api/stocktakes", json={**late, "counts": unknown})
    for query in (
        "",
        "?kind=purchase",
        f"?film={g['portra']}",
        f"?format={g['120']}&limit=1",
        "?from=2026-02-02&to=2026-12-31",
        "?limit=2&offset=1",
        "?limit=0",
        "?limit=201",
        "?kind=theft",
        "?offset=-1",
        "?from=yesterday",
    ):
        s(
            f"movements {query.replace(g['portra'], 'f').replace(g['120'], 'f')}",
            "GET",
            f"/api/stock-movements{query}",
        )
    s("delete given away", "DELETE", f"/api/stock-movements/{given}")
    s("delete it again", "DELETE", f"/api/stock-movements/{given}")

    s("spools", "GET", "/api/bulk-rolls")
    s("spool", "GET", f"/api/bulk-rolls/{spools['priced']}")
    s("unknown spool", "GET", f"/api/bulk-rolls/{NOWHERE}")
    for name, key, body in (
        ("finish", "unpriced", {"finished": True}),
        ("other film", "priced", {"film_id": g["hp5"]}),
        ("no price", "priced", {"cost_pence": None}),
        ("null length", "priced", {"length_mm": None}),
        ("price", "priced", {"cost_pence": 7000, "label": " Bulk one "}),
        ("taken label", "unpriced", {"label": "bulk ONE"}),
    ):
        s(f"spool: {name}", "PATCH", f"/api/bulk-rolls/{spools[key]}", json=body)
    s("spools in use", "GET", "/api/bulk-rolls?include_finished=false")
    s("delete a used spool", "DELETE", f"/api/bulk-rolls/{spools['priced']}")
    spare = s(
        "spare spool",
        "POST",
        "/api/bulk-rolls",
        json={"label": "Spare", "film_id": g["trix"], "length_mm": 1000},
    )
    s("delete a spool", "DELETE", f"/api/bulk-rolls/{spare['id']}")
    return spools


def body(g: dict[str, str], **over: Any) -> dict[str, Any]:
    return {
        "dev_date": "2026-03-01",
        "camera_id": g["fm2"],
        "lens_ids": [g["50"]],
        "format_id": g["35mm"],
        "film_id": g["trix"],
        "ei": 400,
        "developer_id": g["hc110"],
    } | over


def rolls(s: Story, g: dict[str, str]) -> None:
    def roll(name: str, **over: Any) -> Any:
        return s(name, "POST", "/api/rolls", json=body(g, **over))

    first = roll("plain roll")
    second = roll(
        "full roll",
        dev_date="2026-03-05",
        ei="1600",
        dev_time_min="9.50",
        lens_ids=[g["zoom"], g["50"]],
        filter_id=g["yellow"],
        subject="Harbour",
        notes="50% off_peak",
        source="bulk",
    )
    roll(
        "no lens",
        dev_date="2025-03-05",
        camera_id=g["xa"],
        lens_ids=[],
        ei=320,
        dev_time_min=7.25,
        developer_id=g["rodinal"],
    )
    roll(
        "not from stock",
        dev_date="2025-06-05",
        counts_against_stock=False,
        film_id=g["hp5"],
        ei=6400,
        subject="Harbour at night",
    )
    for name, over in {
        "same lens twice": {"lens_ids": [g["50"], g["50"]]},
        "zero ei": {"ei": 0},
        "ei with three places": {"ei": 1.234},
        "huge ei": {"ei": 100000},
        "ei in words": {"ei": "fast"},
        "null ei": {"ei": None},
        "bad source": {"source": "gift"},
        "long subject": {"subject": "x" * 5001},
        "unknown camera": {"camera_id": NOWHERE},
        "unknown lens": {"lens_ids": [NOWHERE]},
        "archived format": {"format_id": g["4x5"]},
        "sold camera": {"camera_id": g["gone"]},
        "no stock": {"film_id": g["hp5"]},
        "a bool for a number": {"ei": True},
        "unknown field": {"iso": 400},
        "unknown loaded roll": {"loaded_roll_id": NOWHERE},
        "time in the date": {"dev_date": "2026-03-01T10:00:00"},
    }.items():
        roll(name, **over)
    at = f"/api/rolls/{second['id']}"
    for name, change in {
        "clear": {"filter_id": None, "notes": None, "dev_time_min": None},
        "reorder lenses": {"lens_ids": [g["50"], g["zoom"]]},
        "no lenses": {"lens_ids": []},
        "ei": {"ei": 800, "dev_date": "2026-03-06"},
        "null camera": {"camera_id": None},
        "null lenses": {"lens_ids": None},
        "to a film out of stock": {"film_id": g["hp5"]},
        "loaded roll": {"loaded_roll_id": NOWHERE},
        "nothing": {},
    }.items():
        s(f"edit: {name}", "PATCH", at, json=change)
    s("roll", "GET", at)
    s("unknown roll", "GET", f"/api/rolls/{NOWHERE}")
    s("nonsense roll", "GET", "/api/rolls/nonsense")
    s("edit unknown roll", "PATCH", f"/api/rolls/{NOWHERE}", json={"ei": 1})
    for query in (
        "",
        "?q=harbour",
        "?q=%25",
        "?q=_",
        "?from=2026-01-01&to=2026-03-01",
        f"?film={g['hp5']}",
        f"?camera={g['xa']}",
        f"?developer={g['rodinal']}",
        "?source=bulk",
        "?limit=1&offset=1",
        "?limit=0",
        "?source=x",
        "?limit=ten",
    ):
        s(f"rolls {re.sub(UUID, 'id', query)}", "GET", f"/api/rolls{query}")
    s("last roll", "GET", f"/api/cameras/{g['fm2']}/last-roll")
    s("last roll of an unused camera", "GET", f"/api/cameras/{g['gone']}/last-roll")
    s("last roll of no camera", "GET", f"/api/cameras/{NOWHERE}/last-roll")
    s("delete", "DELETE", f"/api/rolls/{first['id']}")
    s("delete again", "DELETE", f"/api/rolls/{first['id']}")
    s.as_(
        s.writer,
        "by token",
        "POST",
        "/api/rolls",
        json=body(g, dev_date="2026-03-09", dev_time_min=8),
    )


def loaded(s: Story, g: dict[str, str]) -> None:
    def load(name: str, **over: Any) -> Any:
        base = {
            "camera_id": g["fm2"],
            "film_id": g["trix"],
            "format_id": g["35mm"],
            "ei": 400,
            "loaded_on": "2026-03-10",
        }
        return s(name, "POST", "/api/loaded-rolls", json=base | over)

    first = load("load")
    second = load("load another", ei="800.5", loaded_on="2026-03-12", notes="second")
    third = load("load a back", keep_current=True, loaded_on="2026-03-13", source="bulk")
    load("load without stock", film_id=g["hp5"])
    load("load without counting", film_id=g["hp5"], camera_id=g["xa"], counts_against_stock=False)
    load("load in the sold camera", camera_id=g["gone"])
    load("load nothing", film_id=NOWHERE)
    s("loaded", "GET", "/api/loaded-rolls")
    s("stock while loaded", "GET", "/api/stock")
    for name, item, change in (
        ("reopen", first, {"finished_on": None}),
        ("finish early", second, {"finished_on": "2026-01-01"}),
        ("finish", second, {"finished_on": "2026-03-20", "notes": None}),
        ("null ei", second, {"ei": None}),
        ("no stock", second, {"film_id": g["hp5"]}),
        ("nothing", second, {}),
    ):
        s(f"loaded: {name}", "PATCH", f"/api/loaded-rolls/{item['id']}", json=change)
    s("edit unknown loaded", "PATCH", f"/api/loaded-rolls/{NOWHERE}", json={})
    done = body(g, dev_date="2026-03-25", loaded_roll_id=second["id"])
    s("develop", "POST", "/api/rolls", json=done)
    s("develop again", "POST", "/api/rolls", json=done)
    s("remove without saying how", "DELETE", f"/api/loaded-rolls/{first['id']}")
    s("restock", "DELETE", f"/api/loaded-rolls/{first['id']}?outcome=restock")
    s("wasted", "DELETE", f"/api/loaded-rolls/{third['id']}?outcome=wasted")
    s("wasted again", "DELETE", f"/api/loaded-rolls/{third['id']}?outcome=wasted")
    s("loaded at the end", "GET", "/api/loaded-rolls")
    s("movements at the end", "GET", "/api/stock-movements?kind=given_away")


def dev_times(s: Story, g: dict[str, str]) -> None:
    ref = {"film_id": g["trix"], "ei": 800, "developer_id": g["hc110"], "minutes": "8.5"}
    made = s("reference time", "POST", "/api/dev-time-refs", json=ref)
    s("same reference", "POST", "/api/dev-time-refs", json=ref | {"ei": "800.00"})
    s("unknown film", "POST", "/api/dev-time-refs", json=ref | {"film_id": NOWHERE})
    s("no time", "POST", "/api/dev-time-refs", json=ref | {"minutes": 0})
    other = s(
        "reference alone",
        "POST",
        "/api/dev-time-refs",
        json=ref | {"film_id": g["portra"], "notes": "C41"},
    )
    at = f"/api/dev-time-refs/{made['id']}"
    s("edit reference", "PATCH", at, json={"minutes": 9, "notes": "new"})
    s("null minutes", "PATCH", at, json={"minutes": None})
    s("onto another", "PATCH", at, json={"film_id": g["portra"]})
    s("edit unknown", "PATCH", f"/api/dev-time-refs/{NOWHERE}", json={"minutes": 9})
    s("references", "GET", "/api/dev-time-refs")
    for query in (
        "",
        f"?film={g['trix']}",
        "?ei=800",
        "?ei=400.0",
        f"?developer={g['rodinal']}",
        "?ei=x",
    ):
        s(f"dev times {re.sub(UUID, 'id', query)}", "GET", f"/api/dev-times{query}")
    s("delete reference", "DELETE", f"/api/dev-time-refs/{other['id']}")
    s("delete reference again", "DELETE", f"/api/dev-time-refs/{other['id']}")


def tools(s: Story, g: dict[str, str], spools: dict[str, str]) -> None:
    listed = s.rpc(s.reader, "tools/list", {})["result"]["tools"]
    for tool in listed:
        s.answers[f"tool list: {tool['name']}"] = " ".join(tool["description"].split())
    t = s.tool
    t("ping")
    # reading
    t("list_rolls")
    t(
        "list_rolls",
        note="filtered",
        film="tri-x",
        camera="Nikon FM2n",
        developer=g["hc110"],
        source="factory",
        limit="1",
    )
    t("list_rolls", note="dates", date_from="2026-01-01", date_to="2026-03-05", q="harbour")
    t("list_rolls", note="unknown film", film="Velvia")
    t("list_rolls", note="too many", limit=1000)
    t("list_loaded_rolls")
    t("list_stock_movements", kind="purchase")
    t(
        "list_stock_movements",
        note="filtered",
        film="Portra",
        format="120",
        date_from="2026-01-01",
        offset=0,
    )
    for name in (
        "get_stock",
        "get_bulk_rolls",
        "get_low_stock",
        "get_camera_idle",
        "get_spend",
        "get_stats",
        "get_period_stats",
        "compare_years",
        "get_dev_times",
        "get_inventory",
    ):
        t(name)
    t("get_stats", note="2025", year=2025)
    t("get_period_stats", note="last12", period="last12")
    t("compare_years", note="whole", whole_years=True)
    t("get_dev_times", note="filtered", film="Tri-X", ei="800", developer="hc-110")
    t("get_inventory", note="all", status="all")
    for kind in ("cameras", "lenses", "films", "developers", "filters", "formats"):
        t("list_reference_data", note=kind, kind=kind, include_archived=True)
    t("list_reference_data", note="nonsense", kind="tripods")
    # writing
    t(
        "log_roll",
        note="with a read token",
        who=s.reader,
        dev_date="2026-04-01",
        camera="Olympus XA",
        film="Tri-X",
        ei=400,
        developer="HC-110",
    )
    t(
        "log_roll",
        dev_date="2026-04-01",
        camera="olympus xa",
        film="tri-x",
        ei="400",
        developer="HC-110",
        dev_time_min="6.5",
        subject="Tool",
    )
    made = t(
        "log_roll",
        note="full",
        dev_date="2026-04-02",
        camera="Nikon FM2n",
        film="Portra",
        format="120",
        ei=160,
        developer="R09",
        lenses=["Zoom", "50mm f/1.8"],
        filter="Red",
        notes="n",
        source="bulk",
    )
    t(
        "log_roll",
        note="unknown camera",
        dev_date="2026-04-01",
        camera="Leica",
        film="Tri-X",
        ei=400,
        developer="HC-110",
    )
    t(
        "log_roll",
        note="without stock",
        dev_date="2026-04-01",
        camera="Nikon FM2n",
        film="HP5 Plus",
        ei=400,
        developer="HC-110",
    )
    t("log_roll", note="missing fields", film="Tri-X")
    if made:
        roll = made["id"]
        t("update_roll", roll_id=roll, ei="200", lenses=[], subject="S")
        t("update_roll", note="clear", roll_id=roll, clear=["subject", "filter", "notes"])
        t("update_roll", note="clear what cannot be", roll_id=roll, clear=["film"])
        t("update_roll", note="set and clear", roll_id=roll, subject="x", clear=["subject"])
        t("update_roll", note="nothing", roll_id=roll)
    t("update_roll", note="unknown", roll_id=NOWHERE, ei=1)
    put = t("load_camera", camera="Nikon FM2n", film="Tri-X", ei=400, loaded_on="2026-04-03")
    t(
        "load_camera",
        note="unknown film",
        camera="Nikon FM2n",
        film="Velvia",
        ei=400,
        loaded_on="2026-04-03",
    )
    t(
        "log_roll",
        note="of a loaded film",
        dev_date="2026-04-09",
        camera="Nikon FM2n",
        film="Tri-X",
        ei=400,
        developer="HC-110",
    )
    if put:
        inside = put["id"] if "id" in put else put["loaded"]["id"]
        t("update_loaded_roll", loaded_roll_id=inside, finished_on="2026-04-08", notes="n")
        t("update_loaded_roll", note="clear", loaded_roll_id=inside, clear=["finished_on", "notes"])
        t("update_loaded_roll", note="nothing", loaded_roll_id=inside)
        t(
            "log_roll",
            note="as that roll",
            dev_date="2026-04-09",
            camera="Nikon FM2n",
            film="Tri-X",
            ei=400,
            developer="HC-110",
            loaded_roll=inside,
        )
    t(
        "load_camera",
        note="again",
        camera="Nikon FM2n",
        film="Tri-X",
        ei=400,
        loaded_on="2026-04-10",
    )
    t(
        "log_roll",
        note="as a different roll",
        dev_date="2026-04-10",
        camera="Nikon FM2n",
        film="Tri-X",
        ei=400,
        developer="HC-110",
        loaded_roll="none",
    )
    t(
        "log_roll",
        note="as nonsense",
        dev_date="2026-04-10",
        camera="Nikon FM2n",
        film="Tri-X",
        ei=400,
        developer="HC-110",
        loaded_roll="nonsense",
    )
    ref = t("add_dev_time_ref", film="HP5 Plus", ei="400", developer="R09", minutes=6)
    t("add_dev_time_ref", note="twice", film="HP5 Plus", ei=400, developer="R09", minutes=6)
    if ref:
        t("update_dev_time_ref", ref_id=ref["id"], minutes="6.25", notes="n")
        t("update_dev_time_ref", note="nothing", ref_id=ref["id"])
    t(
        "record_purchase",
        film="Portra",
        format="35mm",
        occurred_on="2026-04-01",
        rolls="3",
        cost_pence=3600,
        supplier="Shop",
    )
    t(
        "record_purchase",
        note="of nothing",
        film="Portra",
        occurred_on="2026-04-01",
        rolls=0,
        cost_pence=1,
    )
    t("record_bulk_load", bulk_roll="bulk one", occurred_on="2026-04-01", rolls=2)
    t(
        "record_bulk_load",
        note="unknown spool",
        bulk_roll="Bulk 9",
        occurred_on="2026-04-01",
        rolls=2,
    )
    t("record_given_away", film="Portra", format="35mm", occurred_on="2026-04-02", rolls=1)
    t(
        "record_given_away",
        note="too many",
        film="Portra",
        format="35mm",
        occurred_on="2026-04-02",
        rolls=100,
    )
    t(
        "record_stock_adjustment",
        film="Portra",
        format="35mm",
        counted=7,
        occurred_on="2026-04-03",
        notes="found",
    )
    t(
        "record_stock_adjustment",
        note="the same",
        film="Portra",
        format="35mm",
        counted=7,
        occurred_on="2026-04-03",
    )
    t(
        "create_bulk_roll",
        label="Bulk 3",
        film="HP5 Plus",
        length_mm=30_480,
        cost_pence=5000,
        bought_on="2026-04-01",
    )
    t("create_bulk_roll", note="twice", label="bulk 3", film="HP5 Plus", length_mm=30_480)
    t("update_bulk_roll", bulk_roll="Bulk 3", used_before_mm=1000, notes="n")
    t("update_bulk_roll", note="finish", bulk_roll="Bulk 3", finished=True)
    t("update_bulk_roll", note="nothing", bulk_roll="Bulk 3")
    t("add_reference_item", kind="films", name="Ektar", film_type="colour", box_iso=100)
    t("add_reference_item", note="film without iso", kind="films", name="Ektachrome")
    t(
        "add_reference_item",
        note="lens",
        kind="lenses",
        name="28mm",
        focal_min_mm=28,
        max_aperture=2.8,
        mount="Nikon F",
    )
    t(
        "add_reference_item",
        note="camera",
        kind="cameras",
        name="Rolleiflex",
        fixed_lens=True,
        notes="n",
    )
    t("add_reference_item", note="filter", kind="filters", name="Orange")
    t("add_reference_item", note="wrong field", kind="developers", name="D-76", box_iso=100)
    t("add_reference_item", note="twice", kind="filters", name="orange")
    t("update_gear", kind="cameras", item="Rolleiflex", status="sold", mount="none")
    t("update_gear", note="lens", kind="lenses", item="28mm", focal_max_mm=35, name="28-35mm")
    t("update_gear", note="wrong field", kind="cameras", item="Olympus XA", focal_min_mm=35)
    t("update_gear", note="nothing", kind="cameras", item="Olympus XA")
    t("update_gear", note="unknown", kind="cameras", item="Leica", status="sold")


def figures(s: Story) -> None:
    for path in (
        "",
        "?year=2025",
        "?year=1800",
        "/period",
        "/period?period=last12",
        "/period?period=x",
        "/compare",
        "/compare?whole_years=true",
        "/camera-idle",
        "/spend",
        "/low-stock",
    ):
        s(f"stats {path}", "GET", f"/api/stats{path}")
    for query in ("", "?limit=2&offset=1", "?limit=0"):
        s(f"activity {query}", "GET", f"/api/audit-events{query}")


def exports(s: Story) -> None:
    for table in export_names(s):
        s("export", "GET", f"/api/export/{table}.csv")
    s("export users", "GET", "/api/export/users.csv")
    s.as_(s.reader, "with a token", "GET", "/api/export/rolls.csv")


def export_names(s: Story) -> list[str]:
    listed = s("exports", "GET", "/api/export")
    return listed if isinstance(listed, list) else next(iter(listed.values()))


def oauth(s: Story) -> None:
    for path in (
        "/.well-known/oauth-authorization-server",
        "/.well-known/oauth-protected-resource/mcp",
        "/.well-known/oauth-protected-resource",
        "/.well-known/openid-configuration",
    ):
        s.as_(s.anyone, "metadata", "GET", path)
    callback = "https://claude.example/callback?x=1"
    good = {"client_name": "Claude <b>", "redirect_uris": [callback, "http://127.0.0.1:9/cb"]}
    for name, doc in {
        "no uris": good | {"redirect_uris": []},
        "plain http": good | {"redirect_uris": ["http://claude.example/cb"]},
        "fragment": good | {"redirect_uris": ["https://claude.example/#x"]},
        "secret client": good | {"token_endpoint_auth_method": "client_secret_basic"},
        "statement": good | {"software_statement": "x"},
        "newline": good | {"client_name": "a\nb"},
        "not an object": [],
    }.items():
        s.as_(s.anyone, f"register: {name}", "POST", "/oauth/register", json=doc)
    s.as_(s.anyone, "register a form", "POST", "/oauth/register", data={"a": "b"})
    s.as_(
        s.anyone,
        "register preflight",
        "OPTIONS",
        "/oauth/register",
        headers={"Origin": "https://claude.example"},
    )
    registered = s.anyone.post("/oauth/register", json=good)
    client = registered.json()["client_id"]
    s.known[client] = "<client>"
    s.note("register", registered)
    digest = hashlib.sha256(VERIFIER.encode()).digest()
    ask = {
        "client_id": client,
        "response_type": "code",
        "redirect_uri": callback,
        "scope": "films:read films:write",
        "state": "abc",
        "resource": f"{PUBLIC}/mcp",
        "code_challenge": base64.urlsafe_b64encode(digest).rstrip(b"=").decode(),
        "code_challenge_method": "S256",
    }
    for name, over in {
        "unknown client": {"client_id": NOWHERE},
        "other redirect": {"redirect_uri": "https://evil.example/"},
        "plain pkce": {"code_challenge_method": "plain"},
        "no pkce": {"code_challenge": ""},
        "token flow": {"response_type": "token"},
        "other resource": {"resource": "https://other.example/mcp"},
        "unknown scope": {"scope": "films:admin"},
    }.items():
        s.note(f"authorize: {name}", s.browser.get("/oauth/authorize", params=ask | over))
    s.note("authorize signed out", s.anyone.get("/oauth/authorize", params=ask))

    def consent(name: str, decision: str) -> str:
        page = s.note(f"{name}: consent page", s.browser.get("/oauth/authorize", params=ask))
        found = re.search(r'name="transaction" value="([^"]+)"', page.text)
        form = {"transaction": found[1] if found else "", "decision": decision}
        s.note(
            f"{name}: elsewhere",
            s.browser.post(
                "/oauth/authorize/consent", data=form, headers={"Origin": "https://evil.example"}
            ),
        )
        done = s.note(f"{name}: {decision}", s.browser.post("/oauth/authorize/consent", data=form))
        return parse_qs(urlparse(done.headers["location"]).query).get("code", [""])[0]

    consent("refuse", "deny")
    code = consent("allow", "approve")
    trade = {
        "grant_type": "authorization_code",
        "client_id": client,
        "code": code,
        "redirect_uri": callback,
        "code_verifier": VERIFIER,
        "resource": f"{PUBLIC}/mcp",
    }
    for name, over in {
        "wrong verifier": {"code_verifier": "w" * 64},
        "wrong grant": {"grant_type": "password"},
        "no code": {"code": ""},
        "unknown code": {"code": "x" * 43},
    }.items():
        s.as_(s.anyone, f"token: {name}", "POST", "/oauth/token", data=trade | over)
    code = consent("allow again", "approve")
    got = s.as_(s.anyone, "token", "POST", "/oauth/token", data=trade | {"code": code}).json()
    s.as_(
        s.anyone,
        "token preflight",
        "OPTIONS",
        "/oauth/token",
        headers={"Origin": "https://claude.example"},
    )
    s("connections", "GET", "/api/connections")
    headers = {"Authorization": f"Bearer {got.get('access_token')}"}
    app = httpx.Client(transport=Transport(s.address), base_url=PUBLIC, headers=headers)
    s.tool(
        "record_purchase",
        who=app,
        note="by an app",
        film="Portra",
        occurred_on="2026-04-05",
        rolls=1,
        cost_pence=1200,
    )
    s.as_(app, "an app's token on the api", "GET", "/api/rolls")
    s("activity of an app", "GET", "/api/audit-events?limit=1")
    renew = {
        "grant_type": "refresh_token",
        "client_id": client,
        "refresh_token": got.get("refresh_token"),
        "scope": "films:read",
    }
    s.as_(s.anyone, "refresh wider", "POST", "/oauth/token", data=renew | {"scope": "films:admin"})
    new = s.as_(s.anyone, "refresh", "POST", "/oauth/token", data=renew).json()
    s.as_(s.anyone, "refresh with the old one", "POST", "/oauth/token", data=renew)
    s.as_(
        s.anyone,
        "refresh after that",
        "POST",
        "/oauth/token",
        data=renew | {"refresh_token": new.get("refresh_token")},
    )
    code = consent("allow a third time", "approve")
    got = s.as_(
        s.anyone, "token a third time", "POST", "/oauth/token", data=trade | {"code": code}
    ).json()
    s.as_(s.anyone, "code used twice", "POST", "/oauth/token", data=trade | {"code": code})
    s.as_(
        s.anyone,
        "revoke a token",
        "POST",
        "/oauth/revoke",
        data={"token": got.get("access_token"), "client_id": client},
    )
    s.as_(
        s.anyone,
        "revoke junk",
        "POST",
        "/oauth/revoke",
        data={"token": "junk", "client_id": client},
    )
    s.as_(s.anyone, "revoke nothing", "POST", "/oauth/revoke", data={})
    consented = consent("allow a last time", "approve")
    s.anyone.post("/oauth/token", data=trade | {"code": consented})
    s("disconnect", "DELETE", f"/api/connections/{client}")
    s("disconnect again", "DELETE", f"/api/connections/{client}")


def pages(s: Story) -> None:
    for path in (
        "/",
        "/rolls/2026",
        "/assets/none.js",
        "/api",
        "/api/nope",
        "/oauth/nope",
        "/openapi.json",
        "/mcp/nope",
        "/.well-known/nope",
        "/%00",
    ):
        s.as_(s.anyone, "page", "GET", path)
    s.as_(s.anyone, "page", "POST", "/rolls")
    s.as_(s.browser, "method", "PUT", "/api/rolls")
    s.as_(s.anyone, "method", "DELETE", "/api/health")
    for path in ("/api/docs", "/api/redoc"):
        s.browser.get(path)


def signing_out(s: Story) -> None:
    s("sign out", "POST", "/api/auth/logout")
    s("signed out", "GET", "/api/me")
