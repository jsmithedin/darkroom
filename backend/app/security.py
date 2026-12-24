"""Start-up secret check and the security headers sent with every response."""

from starlette.datastructures import MutableHeaders
from starlette.types import ASGIApp, Message, Receive, Scope, Send

from app.config import Settings

PLACEHOLDER_SECRETS = ("", "change-me")

_LOCKED = "object-src 'none'; base-uri 'none'; frame-ancestors 'none'"
APP_CSP = f"default-src 'self'; img-src 'self' data:; {_LOCKED}"
# Responses may set their own policy, which wins: these are the looser ones.
INLINE_STYLE_CSP = f"default-src 'none'; style-src 'unsafe-inline'; {_LOCKED}"
SWAGGER_CSP = (
    "default-src 'self'; script-src https://cdn.jsdelivr.net 'unsafe-inline'; "
    "style-src https://cdn.jsdelivr.net 'unsafe-inline'; "
    f"img-src 'self' data: https://fastapi.tiangolo.com; {_LOCKED}"
)
REDOC_CSP = (
    "default-src 'self'; script-src https://cdn.jsdelivr.net; "
    "style-src 'unsafe-inline' https://fonts.googleapis.com; "
    "font-src https://fonts.gstatic.com; worker-src blob:; "
    f"img-src 'self' data: https://fastapi.tiangolo.com https://cdn.redoc.ly; {_LOCKED}"
)


def check_session_secret(settings: Settings) -> None:
    """A published placeholder would let anyone sign cookies, so never serve https with one."""
    if (
        settings.public_base_url.startswith("https://")
        and settings.session_secret in PLACEHOLDER_SECRETS
    ):
        raise RuntimeError("Set SESSION_SECRET to a long random value before serving over https")


class SecurityHeaders:
    """Plain ASGI, not `BaseHTTPMiddleware`, so MCP streaming responses pass straight through."""

    def __init__(self, app: ASGIApp, https: bool) -> None:
        self.app = app
        self.headers = {
            "Content-Security-Policy": APP_CSP,
            "X-Content-Type-Options": "nosniff",
            "Referrer-Policy": "same-origin",
        }
        if https:
            self.headers["Strict-Transport-Security"] = "max-age=31536000"

    async def __call__(self, scope: Scope, receive: Receive, send: Send) -> None:
        async def send_with_headers(message: Message) -> None:
            if message["type"] == "http.response.start":
                headers = MutableHeaders(scope=message)
                for name, value in self.headers.items():
                    headers.setdefault(name, value)
            await send(message)

        await self.app(scope, receive, send_with_headers if scope["type"] == "http" else send)
