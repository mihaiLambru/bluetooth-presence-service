"""Scan buttons: one for every device and one for all of them."""

from __future__ import annotations

from homeassistant.components.button import ButtonEntity
from homeassistant.core import HomeAssistant, callback
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from . import BtPresenceConfigEntry
from .api import BtPresenceError
from .const import LEGACY_ENTITY_PREFIX
from .coordinator import BtPresenceCoordinator
from .entity import BtPresenceEntity, address_slug


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BtPresenceConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    async_add_entities([ScanAllButton(coordinator)])
    known: set[str] = set()

    @callback
    def add_new_devices() -> None:
        new = [a for a in coordinator.data["devices"] if a not in known]
        known.update(new)
        async_add_entities(ScanDeviceButton(coordinator, a) for a in new)

    add_new_devices()
    entry.async_on_unload(coordinator.async_add_listener(add_new_devices))


class ScanAllButton(BtPresenceEntity, ButtonEntity):
    _attr_name = "Scan all"

    def __init__(self, coordinator: BtPresenceCoordinator) -> None:
        super().__init__(coordinator)
        self._attr_unique_id = f"{self._service_id}_scan_all"
        self.entity_id = f"button.{LEGACY_ENTITY_PREFIX}_scan_all"

    async def async_press(self) -> None:
        try:
            await self.coordinator.client.scan_all()
        except BtPresenceError as err:
            raise HomeAssistantError(f"cannot start the scan: {err}") from err


class ScanDeviceButton(BtPresenceEntity, ButtonEntity):
    def __init__(self, coordinator: BtPresenceCoordinator, address: str) -> None:
        super().__init__(coordinator)
        self._address = address
        self._attr_unique_id = f"{self._service_id}_scan_{address_slug(address)}"
        self.entity_id = f"button.{LEGACY_ENTITY_PREFIX}_scan_{address_slug(address)}"

    @property
    def name(self) -> str:
        device = self.coordinator.data["devices"].get(self._address) or {}
        return f"Scan {device.get('name') or self._address}"

    async def async_press(self) -> None:
        try:
            await self.coordinator.client.scan_device(self._address)
        except BtPresenceError as err:
            raise HomeAssistantError(f"cannot start the scan: {err}") from err
