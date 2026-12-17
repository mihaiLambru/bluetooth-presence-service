"""Constants for the Bluetooth Presence integration."""

DOMAIN = "bt_presence"

CONF_API_KEY = "api_key"
DEFAULT_PORT = 8099

# Entity ids are `<platform>.<ENTITY_PREFIX>_<name>`, independent of the service name
# announced by the service, so renaming the service does not change them.
ENTITY_PREFIX = "bluetooth_presence_service"
