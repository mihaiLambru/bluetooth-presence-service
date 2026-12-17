"""How long a manual scan waits for devices."""

from __future__ import annotations

from homeassistant.components.number import NumberDeviceClass, NumberEntity, NumberMode
from homeassistant.const import EntityCategory, UnitOfTime
from homeassistant.core import HomeAssistant
from homeassistant.exceptions import HomeAssistantError
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from . import BtPresenceConfigEntry
from .api import BtPresenceError
from .const import LEGACY_ENTITY_PREFIX
from .coordinator import BtPresenceCoordinator
from .entity import BtPresenceEntity


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BtPresenceConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    async_add_entities([ScanTimeoutNumber(entry.runtime_data)])


class ScanTimeoutNumber(BtPresenceEntity, NumberEntity):
    _attr_name = "Timeout"
    _attr_entity_category = EntityCategory.CONFIG
    _attr_device_class = NumberDeviceClass.DURATION
    _attr_native_unit_of_measurement = UnitOfTime.SECONDS
    _attr_native_min_value = 1
    _attr_native_max_value = 3600
    _attr_native_step = 1
    _attr_mode = NumberMode.BOX

    def __init__(self, coordinator: BtPresenceCoordinator) -> None:
        super().__init__(coordinator)
        self._attr_unique_id = f"{self._service_id}_scan_timeout"
        self.entity_id = f"number.{LEGACY_ENTITY_PREFIX}_timeout"

    @property
    def native_value(self) -> float:
        return self.coordinator.data["settings"]["scan_timeout"]

    async def async_set_native_value(self, value: float) -> None:
        try:
            await self.coordinator.client.set_settings(scan_timeout=int(value))
        except BtPresenceError as err:
            raise HomeAssistantError(f"cannot change the timeout: {err}") from err
