"""Keeps the service state up to date from the WebSocket, with a slow REST fallback."""

from __future__ import annotations

import asyncio
import logging
from datetime import timedelta
from typing import Any

import aiohttp
from homeassistant.config_entries import ConfigEntry
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import ConfigEntryAuthFailed
from homeassistant.helpers.update_coordinator import DataUpdateCoordinator, UpdateFailed

from .api import ApiError, BtPresenceClient, BtPresenceError, CannotConnect, InvalidAuth
from .const import DOMAIN
from .state import Data, apply_event, snapshot_to_data

_LOGGER = logging.getLogger(__name__)

# Events arrive over the WebSocket; this poll only repairs a state that drifted and
# notices a dead service when the socket is silent.
FALLBACK_POLL = timedelta(minutes=5)
MAX_BACKOFF = 60


class BtPresenceCoordinator(DataUpdateCoordinator[Data]):
    """Holds the devices, settings and scanning flag of one service."""

    config_entry: ConfigEntry

    def __init__(
        self,
        hass: HomeAssistant,
        entry: ConfigEntry,
        client: BtPresenceClient,
        info: dict[str, Any],
    ) -> None:
        super().__init__(
            hass,
            _LOGGER,
            name=DOMAIN,
            config_entry=entry,
            update_interval=FALLBACK_POLL,
        )
        self.client = client
        self.info = info
        self._socket_down = False

    @property
    def available(self) -> bool:
        return self.last_update_success and not self._socket_down

    async def _async_update_data(self) -> Data:
        try:
            return snapshot_to_data(await self.client.get_state())
        except InvalidAuth as err:
            raise ConfigEntryAuthFailed(str(err)) from err
        except (CannotConnect, ApiError) as err:
            raise UpdateFailed(str(err)) from err

    def start_listening(self) -> None:
        """Starts the WebSocket task. It is cancelled when the entry unloads."""
        self.config_entry.async_create_background_task(
            self.hass, self._listen(), f"{DOMAIN} websocket"
        )

    def _set_socket_down(self, down: bool) -> None:
        if self._socket_down != down:
            self._socket_down = down
            self.async_update_listeners()

    async def _listen(self) -> None:
        backoff = 1
        while True:
            try:
                socket = await self.client.ws_connect()
                async with socket:
                    self._set_socket_down(False)
                    backoff = 1
                    async for message in socket:
                        if message.type is aiohttp.WSMsgType.TEXT:
                            self._handle(message.json())
                        elif message.type in (
                            aiohttp.WSMsgType.CLOSE,
                            aiohttp.WSMsgType.CLOSING,
                            aiohttp.WSMsgType.CLOSED,
                            aiohttp.WSMsgType.ERROR,
                        ):
                            break
                _LOGGER.debug("WebSocket closed, reconnecting")
            except InvalidAuth:
                self.config_entry.async_start_reauth(self.hass)
                return
            except (BtPresenceError, aiohttp.ClientError, TimeoutError, ValueError) as err:
                _LOGGER.debug("WebSocket error: %s", err)
            self._set_socket_down(True)
            await asyncio.sleep(backoff)
            backoff = min(backoff * 2, MAX_BACKOFF)

    def _handle(self, event: dict[str, Any]) -> None:
        current = self.data if self.data is not None else {"devices": {}}
        new = apply_event(current, event)
        if new is None:
            _LOGGER.debug("Ignoring unknown event %s", event.get("type"))
            return
        self.async_set_updated_data(new)
