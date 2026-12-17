"""Pure helpers that keep the local copy of the service state in sync.

No Home Assistant imports here, so they can be unit tested on their own.
"""

from __future__ import annotations

from typing import Any

Data = dict[str, Any]


def snapshot_to_data(snapshot: dict[str, Any]) -> Data:
    """Turns a `/state` response or a `snapshot` event into the coordinator data."""
    return {
        "devices": {device["address"]: device for device in snapshot["devices"]},
        "settings": snapshot["settings"],
        "scanning": bool(snapshot["scanning"]),
    }


def apply_event(data: Data, event: dict[str, Any]) -> Data | None:
    """Returns the data after a WebSocket event, or None if the event is unknown."""
    kind = event.get("type")
    if kind == "snapshot":
        return snapshot_to_data(event)
    if kind == "device_update":
        device = event["device"]
        return {**data, "devices": {**data["devices"], device["address"]: device}}
    if kind == "settings_update":
        return {**data, "settings": event["settings"]}
    if kind == "scanning":
        return {**data, "scanning": bool(event["scanning"])}
    return None
