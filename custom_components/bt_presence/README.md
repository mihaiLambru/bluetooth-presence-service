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

Entity ids do not depend on the name of the service:
`device_tracker.bluetooth_presence_service_device_tracker_<address>` (address in lower case with
underscores), `button.bluetooth_presence_service_scan_all`,
`button.bluetooth_presence_service_scan_<address>`, `select.bluetooth_presence_service_scan_preset`,
`number.bluetooth_presence_service_timeout` and `binary_sensor.bluetooth_presence_service_scanning`.

## Tests

```bash
python -m unittest discover -s tests
```
