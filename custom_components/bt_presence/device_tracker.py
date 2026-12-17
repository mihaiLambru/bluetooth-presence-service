"""One tracker per device in the service's `devices_list`."""

from __future__ import annotations

from typing import Any

from homeassistant.components.device_tracker import ScannerEntity, SourceType
from homeassistant.core import HomeAssistant, callback
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from . import BtPresenceConfigEntry
from .const import LEGACY_ENTITY_PREFIX
from .coordinator import BtPresenceCoordinator
from .entity import BtPresenceEntity, address_slug


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BtPresenceConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    coordinator = entry.runtime_data
    known: set[str] = set()

    @callback
    def add_new_devices() -> None:
        new = [a for a in coordinator.data["devices"] if a not in known]
        known.update(new)
        async_add_entities(BtPresenceTracker(coordinator, a) for a in new)

    add_new_devices()
    entry.async_on_unload(coordinator.async_add_listener(add_new_devices))


class BtPresenceTracker(BtPresenceEntity, ScannerEntity):
    """Home while the device was seen in the last scan, away when it was not."""

    _attr_source_type = SourceType.BLUETOOTH_LE
    # ScannerEntity defaults to disabled (router clients); these are the point of the integration.
    _attr_entity_registry_enabled_default = True

    def __init__(self, coordinator: BtPresenceCoordinator, address: str) -> None:
        super().__init__(coordinator)
        self._address = address
        # ScannerEntity takes its unique id from `mac_address` and ignores
        # `_attr_unique_id`. With a bonded phone BlueZ reports the stable identity address.
        self._attr_mac_address = address.lower()
        self.entity_id = (
            f"device_tracker.{LEGACY_ENTITY_PREFIX}_device_tracker_{address_slug(address)}"
        )

    @property
    def _device(self) -> dict[str, Any] | None:
        return self.coordinator.data["devices"].get(self._address)

    @property
    def name(self) -> str:
        device = self._device
        return (device or {}).get("name") or self._address

    @property
    def available(self) -> bool:
        # Unknown until the first scan has run, so no automation sees a false "away".
        device = self._device
        return super().available and device is not None and device["state"] is not None

    @property
    def is_connected(self) -> bool:
        device = self._device
        return device is not None and device["state"] == "home"

    @property
    def extra_state_attributes(self) -> dict[str, Any]:
        device = self._device or {}
        return {
            "address": self._address,
            "rssi": device.get("rssi"),
            "last_seen": device.get("last_seen"),
        }
