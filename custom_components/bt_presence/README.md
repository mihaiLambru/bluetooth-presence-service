# Bluetooth Presence (Home Assistant integration)

Client for [bt-presence-service](../../service/README.md). It receives presence changes over a
WebSocket (no polling) and creates, for one service:

| Platform | Entity |
|---|---|
| `device_tracker` | one per device in the service's `devices_list`, with `rssi` and `last_seen` attributes |
| `button` | `Scan all` and one `Scan <device>` per device |
| `select` | `Scan preset` (often / balanced / rarely / never / continuous) |
| `number` | `Timeout` (seconds a manual scan waits) |
| `binary_sensor` | `Scanning` |

A tracker is unavailable until its device has been scanned once, so a restart never looks like
"everyone left".

## Install

Copy this folder to `<home assistant config>/custom_components/bt_presence/` and restart Home
Assistant. The service is found through mDNS (`_btpresence._tcp.local.`) when Home Assistant can
see the network (host networking); otherwise add it by hand under Settings > Devices & services,
with the host, port (8099) and the `api_key` of the service.

## Entity ids

New entities request the entity ids of the old MQTT service
(`device_tracker.bluetooth_presence_service_device_tracker_<address>`,
`button.bluetooth_presence_service_scan_all`, ...), so automations keep working. Delete the old MQTT
entities first (Settings > Devices & services > MQTT), or the new ones get a `_2` suffix.

## Tests

```bash
python -m unittest discover -s tests
```
