"""Constants for the Bluetooth Presence integration."""

DOMAIN = "bt_presence"

CONF_API_KEY = "api_key"
DEFAULT_PORT = 8099

# The Python/MQTT service this integration replaces published its entities under this
# device name. New entities request the same entity ids so existing automations keep
# working once the old MQTT entities have been removed from the entity registry.
LEGACY_ENTITY_PREFIX = "bluetooth_presence_service"
