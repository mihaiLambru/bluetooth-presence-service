"""Base entity shared by every platform."""

from __future__ import annotations

from homeassistant.helpers.device_registry import DeviceInfo
from homeassistant.helpers.update_coordinator import CoordinatorEntity

from .const import DOMAIN
from .coordinator import BtPresenceCoordinator


class BtPresenceEntity(CoordinatorEntity[BtPresenceCoordinator]):
    """An entity of the service device."""

    _attr_has_entity_name = True

    def __init__(self, coordinator: BtPresenceCoordinator) -> None:
        super().__init__(coordinator)
        info = coordinator.info
        self._service_id: str = info["id"]
        self._attr_device_info = DeviceInfo(
            identifiers={(DOMAIN, self._service_id)},
            name=info["name"],
            manufacturer="bt-presence-service",
            model="BLE presence scanner",
            sw_version=info.get("version"),
        )

    @property
    def available(self) -> bool:
        return self.coordinator.available


def address_slug(address: str) -> str:
    """`AC:DF:A1:C3:80:E3` -> `ac_df_a1_c3_80_e3`."""
    return address.replace(":", "_").lower()
