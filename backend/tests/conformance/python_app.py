"""The Python app with a fake Google and test routes, for `uvicorn --factory`."""

from fastapi import APIRouter, FastAPI, Request

from app.auth.google import Identity
from app.config import Settings
from app.main import create_app
from tests.support import FakeOIDC, mount_routes, scoped_routes


def app() -> FastAPI:
    built = create_app(Settings())
    fake = FakeOIDC()
    built.state.oidc = fake
    router = APIRouter(prefix="/api/_test")

    @router.post("/oidc")
    async def oidc(request: Request) -> None:
        body = await request.json()
        fake.fail = body.pop("fail")
        fake.identity = Identity(**body)

    mount_routes(built, scoped_routes())
    mount_routes(built, router)
    return built
