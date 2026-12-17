"""Client for the bt-presence-service REST and WebSocket API (v1)."""

from __future__ import annotations

import asyncio
from typing import Any

import aiohttp

REQUEST_TIMEOUT = 10


class BtPresenceError(Exception):
    """Base class for errors talking to the service."""


class CannotConnect(BtPresenceError):
    """The service is unreachable."""


class InvalidAuth(BtPresenceError):
    """The API key was rejected."""


class ApiError(BtPresenceError):
    """The service answered with an error."""


class BtPresenceClient:
    """Thin async wrapper around the service API."""

    def __init__(
        self, session: aiohttp.ClientSession, host: str, port: int, api_key: str
    ) -> None:
        self._session = session
        self._api_key = api_key
        bracketed = f"[{host}]" if ":" in host and not host.startswith("[") else host
        self._base = f"{bracketed}:{port}/api/v1"

    def _headers(self, auth: bool) -> dict[str, str]:
        return {"Authorization": f"Bearer {self._api_key}"} if auth else {}

    async def _request(
        self,
        method: str,
        path: str,
        *,
        json: dict[str, Any] | None = None,
        auth: bool = True,
    ) -> Any:
        try:
            async with asyncio.timeout(REQUEST_TIMEOUT):
                async with self._session.request(
                    method,
                    f"http://{self._base}{path}",
                    json=json,
                    headers=self._headers(auth),
                ) as response:
                    if response.status == 401:
                        raise InvalidAuth("the API key was rejected")
                    try:
                        body = await response.json(content_type=None)
                    except ValueError as err:
                        raise ApiError("the service sent an invalid response") from err
                    if response.status >= 400:
                        message = body.get("error") if isinstance(body, dict) else None
                        raise ApiError(message or f"HTTP {response.status}")
                    return body
        except (aiohttp.ClientError, TimeoutError) as err:
            raise CannotConnect(str(err) or type(err).__name__) from err

    async def get_info(self) -> dict[str, Any]:
        """Service id, name and version. Needs no API key."""
        return await self._request("GET", "/info", auth=False)

    async def get_state(self) -> dict[str, Any]:
        return await self._request("GET", "/state")

    async def scan_all(self) -> None:
        await self._request("POST", "/scan")

    async def scan_device(self, address: str) -> None:
        await self._request("POST", f"/devices/{address}/scan")

    async def set_settings(
        self, *, preset: str | None = None, scan_timeout: int | None = None
    ) -> None:
        body: dict[str, Any] = {}
        if preset is not None:
            body["preset"] = preset
        if scan_timeout is not None:
            body["scan_timeout"] = scan_timeout
        await self._request("PUT", "/settings", json=body)

    async def ws_connect(self) -> aiohttp.ClientWebSocketResponse:
        """Opens the event WebSocket. The first message is always a snapshot."""
        try:
            async with asyncio.timeout(REQUEST_TIMEOUT):
                return await self._session.ws_connect(
                    f"ws://{self._base}/ws", headers=self._headers(True), heartbeat=30
                )
        except aiohttp.WSServerHandshakeError as err:
            if err.status == 401:
                raise InvalidAuth("the API key was rejected") from err
            raise CannotConnect(f"HTTP {err.status}") from err
        except (aiohttp.ClientError, TimeoutError) as err:
            raise CannotConnect(str(err) or type(err).__name__) from err
