"""The automatic scan preset."""

from __future__ import annotations

from homeassistant.components.select import SelectEntity
from homeassistant.const import EntityCategory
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
    async_add_entities([ScanPresetSelect(entry.runtime_data)])


class ScanPresetSelect(BtPresenceEntity, SelectEntity):
    _attr_name = "Scan preset"
    _attr_entity_category = EntityCategory.CONFIG
    _attr_translation_key = "scan_preset"

    def __init__(self, coordinator: BtPresenceCoordinator) -> None:
        super().__init__(coordinator)
        self._attr_unique_id = f"{self._service_id}_scan_preset"
        self.entity_id = f"select.{LEGACY_ENTITY_PREFIX}_scan_preset"

    @property
    def options(self) -> list[str]:
        return list(self.coordinator.data["settings"]["presets"])

    @property
    def current_option(self) -> str | None:
        return self.coordinator.data["settings"]["preset"]

    async def async_select_option(self, option: str) -> None:
        try:
            await self.coordinator.client.set_settings(preset=option)
        except BtPresenceError as err:
            raise HomeAssistantError(f"cannot change the preset: {err}") from err
