# Bluetooth Presence for Home Assistant

Presence detection for Bluetooth LE devices (phones, watches) that you can trigger on demand,
unlike the stock Home Assistant Bluetooth presence. Scan for a device longer when you are on your
way home, scan one device alone, or let it scan on a schedule.

Two parts:

| Part | What it is |
|---|---|
| [`service/`](service/README.md) | Rust service. Scans with BlueZ and serves a REST + WebSocket API (v1). Announces itself over mDNS. |
| [`custom_components/bt_presence/`](custom_components/bt_presence/README.md) | Home Assistant integration. Talks to the service and creates trackers, scan buttons, a preset select, a timeout number and a scanning sensor. |

## Quick start

1. Write a `config.json` (see [service/README.md](service/README.md)) with your devices and an `api_key`.
2. Run the service next to `bluetoothd`, for example with Docker:

   ```bash
   docker build -t bluetooth-presence-service service/
   docker run -d --name bt-presence --restart unless-stopped --network host \
     -v /var/run/dbus:/var/run/dbus \
     -v $PWD/config.json:/config/config.json:ro \
     -v bt-data:/data \
     bluetooth-presence-service
   ```

3. Copy `custom_components/bt_presence` into your Home Assistant `config/custom_components/`,
   restart Home Assistant and add **Bluetooth Presence** under Devices & services.
4. Pair iPhones with the host once, so their rotating addresses resolve to a stable one
   ([how](service/README.md#tracking-iphones)).

## Development

```bash
cd service && cargo test          # service
python -m unittest discover -s tests   # integration helpers
```

## License

See [LICENSE](LICENSE).
