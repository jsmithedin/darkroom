"""Connected apps: browser session only, so an app cannot manage other apps."""

from typing import Annotated

from fastapi import APIRouter, Depends, HTTPException, Response
from sqlalchemy.ext.asyncio import AsyncSession

from app.auth.principal import Principal, require_session_principal
from app.db import get_session
from app.services import connections

router = APIRouter(prefix="/api/connections", tags=["connections"])

Browser = Annotated[Principal, Depends(require_session_principal)]
Db = Annotated[AsyncSession, Depends(get_session)]


@router.get("")
async def list_connections(who: Browser, db: Db) -> list[connections.Connection]:
    return await connections.list_connections(db, who.user_id)


@router.delete("/{client_id}", status_code=204)
async def revoke_connection(client_id: str, who: Browser, db: Db) -> Response:
    if not await connections.revoke_connection(db, who.user_id, client_id):
        raise HTTPException(status_code=404, detail="That app is not connected.")
    return Response(status_code=204)
