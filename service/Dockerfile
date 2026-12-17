# Build from the service/ directory:
#   docker build -t bluetooth-presence-service service/
FROM rust:1-bookworm AS build

RUN apt-get update \
    && apt-get install -y --no-install-recommends libdbus-1-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-slim

# libdbus talks to the host's bluetoothd over the system D-Bus socket; bluez itself
# is not needed in the container.
RUN apt-get update \
    && apt-get install -y --no-install-recommends libdbus-1-3 \
    && rm -rf /var/lib/apt/lists/*

COPY --from=build /src/target/release/bt-presence-service /usr/local/bin/bt-presence-service

ENV DBUS_SYSTEM_BUS_ADDRESS=unix:path=/var/run/dbus/system_bus_socket \
    BT_CONFIG=/config/config.json \
    BT_DATA_DIR=/data \
    RUST_LOG=info

VOLUME /data
EXPOSE 8099

# Run with host networking (mDNS discovery needs it) and mount:
#   -v /var/run/dbus:/var/run/dbus   -v ./config.json:/config/config.json:ro   -v bt-data:/data
CMD ["bt-presence-service"]
