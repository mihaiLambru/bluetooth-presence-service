"""Bluetooth Presence: presence of BLE devices, scanned by bt-presence-service."""

from __future__ import annotations

from homeassistant.config_entries import ConfigEntry
from homeassistant.const import CONF_HOST, CONF_PORT, Platform
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import ConfigEntryAuthFailed, ConfigEntryNotReady
from homeassistant.helpers.aiohttp_client import async_get_clientsession

from .api import BtPresenceClient, CannotConnect, InvalidAuth
from .const import CONF_API_KEY
from .coordinator import BtPresenceCoordinator

PLATFORMS = [
    Platform.BINARY_SENSOR,
    Platform.BUTTON,
    Platform.DEVICE_TRACKER,
    Platform.NUMBER,
    Platform.SELECT,
]

type BtPresenceConfigEntry = ConfigEntry[BtPresenceCoordinator]


async def async_setup_entry(hass: HomeAssistant, entry: BtPresenceConfigEntry) -> bool:
    client = BtPresenceClient(
        async_get_clientsession(hass),
        entry.data[CONF_HOST],
        entry.data[CONF_PORT],
        entry.data[CONF_API_KEY],
    )
    try:
        info = await client.get_info()
    except CannotConnect as err:
        raise ConfigEntryNotReady(f"cannot reach the service: {err}") from err

    coordinator = BtPresenceCoordinator(hass, entry, client, info)
    try:
        await coordinator.async_config_entry_first_refresh()
    except ConfigEntryAuthFailed:
        raise
    except InvalidAuth as err:  # pragma: no cover - the coordinator maps this already
        raise ConfigEntryAuthFailed(str(err)) from err

    entry.runtime_data = coordinator
    await hass.config_entries.async_forward_entry_setups(entry, PLATFORMS)
    coordinator.start_listening()
    return True


async def async_unload_entry(hass: HomeAssistant, entry: BtPresenceConfigEntry) -> bool:
    return await hass.config_entries.async_unload_platforms(entry, PLATFORMS)
