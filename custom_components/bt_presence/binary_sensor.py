"""Whether a scan is running right now."""

from __future__ import annotations

from homeassistant.components.binary_sensor import BinarySensorEntity
from homeassistant.core import HomeAssistant
from homeassistant.helpers.entity_platform import AddEntitiesCallback

from . import BtPresenceConfigEntry
from .const import LEGACY_ENTITY_PREFIX
from .coordinator import BtPresenceCoordinator
from .entity import BtPresenceEntity


async def async_setup_entry(
    hass: HomeAssistant,
    entry: BtPresenceConfigEntry,
    async_add_entities: AddEntitiesCallback,
) -> None:
    async_add_entities([ScanningSensor(entry.runtime_data)])


class ScanningSensor(BtPresenceEntity, BinarySensorEntity):
    _attr_name = "Scanning"

    def __init__(self, coordinator: BtPresenceCoordinator) -> None:
        super().__init__(coordinator)
        self._attr_unique_id = f"{self._service_id}_scanning"
        self.entity_id = f"binary_sensor.{LEGACY_ENTITY_PREFIX}_scanning"

    @property
    def is_on(self) -> bool:
        return self.coordinator.data["scanning"]
