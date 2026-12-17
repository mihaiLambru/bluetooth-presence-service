# bt-presence-service (Rust)

BLE presence scanner for Home Assistant. It scans for the devices in `config.json`
and exposes their state through a small REST + WebSocket API. The Home Assistant
integration in `custom_components/bt_presence/` is the client of that API.

## Build and test

Needs `build-essential`, `pkg-config` and `libdbus-1-dev` (Debian/Ubuntu).

```bash
cd service
cargo test                       # everything, including the mock-backed scan tests
cargo test --no-default-features # without the BlueZ backend (no libdbus needed)
cargo build --release
```

## Run

```bash
BT_CONFIG=config.json BT_DATA_DIR=./data ./target/release/bt-presence-service
```

Needs `bluetoothd` on the system D-Bus. Set `RUST_LOG=debug` for more logging.

### config.json

```json
{
  "devices_list": ["AC:DF:A1:C3:80:E3", { "address": "12:34:56:78:90:AB", "name": "Watch" }],
  "scan_timeout": 60,
  "automatic_scan_preset": "balanced",
  "http_port": 8099,
  "api_key": "choose-a-long-random-string",
  "name": "Bluetooth Presence Service"
}
```

Only `devices_list` is required. Unknown keys are ignored.

| Key | Default | Meaning |
|---|---|---|
| `scan_timeout` | 60 | Seconds a manual scan waits for devices (1..3600) |
| `automatic_scan_preset` | `balanced` | `often` 30 s, `balanced` 10 min, `rarely` 1 h, `never`, `continuous` |
| `http_port` | 8099 | API port |
| `api_key` | generated | Bearer token. If missing, one is generated on first start, logged once and kept in `state.json` |
| `name` | Bluetooth Presence Service | Name announced over mDNS |

Environment overrides: `BT_CONFIG` (config path), `BT_DATA_DIR` (where `state.json` lives),
`BT_HTTP_PORT`, `BT_API_KEY`.

`state.json` keeps the service id, the preset and timeout changed from Home Assistant
(they win over `config.json`) and the generated API key.

### Docker

```bash
docker build -t bluetooth-presence-service service/
docker run -d --name bt-presence --network host \
  -v /var/run/dbus:/var/run/dbus \
  -v $PWD/config.json:/config/config.json:ro \
  -v bt-data:/data \
  bluetooth-presence-service
```

Host networking is needed for the mDNS announcement (`_btpresence._tcp.local.`).

## API (v1)

All routes except `/info` need `Authorization: Bearer <api key>`.

| Method | Path | |
|---|---|---|
| GET | `/api/v1/info` | `{"id", "name", "version"}` |
| GET | `/api/v1/state` | `{"devices": [{"address", "name", "state", "rssi", "last_seen"}], "settings": {"preset", "presets", "scan_timeout"}, "scanning"}` |
| POST | `/api/v1/scan` | Scan all devices (202) |
| POST | `/api/v1/devices/{address}/scan` | Scan one device (202, 404 if unknown) |
| PUT | `/api/v1/settings` | `{"preset"?, "scan_timeout"?}` (400 if invalid) |
| GET | `/api/v1/ws` | WebSocket |

`state` is `"home"`, `"not_home"` or `null` (not scanned yet). WebSocket messages are
`{"type": ...}` objects: `snapshot` (sent on connect, same shape as `/state`),
`device_update` (`device`), `settings_update` (`settings`), `scanning` (`scanning`).

## How a scan works

A scan runs LE discovery on the default adapter and stops as soon as every requested
device was seen, or after the timeout. Devices not seen become `not_home`. Scans run one
at a time; extra requests wait in a short queue.

Other behaviour worth knowing:

- The per-device scan button scans only that device.
- Preset and timeout survive restarts.
- The first automatic scan runs at startup (unless the preset is `never`).
- `rssi` and `last_seen` are pushed on every sighting; `not_home` only when it changes.
- Phones that are paired with the host are never removed from BlueZ, so the bond that resolves
  their rotating private address is kept. Pair them once with `bluetoothctl` (see below).

## Tracking iPhones

iPhones advertise with a random address that changes regularly. Pair each phone once
(`bluetoothctl`: `agent DisplayYesNo`, `default-agent`, `pairable on`, `discoverable on`, then
choose the Pi on the phone and confirm; finally `trust <address>`). BlueZ then resolves the random
address to the stable one you put in `config.json`.
