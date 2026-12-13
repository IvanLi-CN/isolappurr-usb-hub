use super::*;

#[test]
fn name_cache_update_does_not_change_local_profile_name_or_transports() {
    let mut profile = DeviceProfile {
        id: "aabbcc001122".to_string(),
        name: "Local alias".to_string(),
        hostname: None,
        device_name_cache: None,
        transports: Some(DeviceProfileTransports {
            http_base_url: Some("http://192.168.1.42".to_string()),
            local_usb_port_path: Some("/dev/cu.usbmodem101".to_string()),
            web_serial_label: None,
        }),
        legacy_transport: None,
        identity: None,
        last_seen_at: None,
    };
    apply_device_name_cache_fields(
        &mut profile,
        DeviceNameCache::Unset,
        Some("isolapurr-usb-hub-aabbcc001122".to_string()),
    );
    assert_eq!(profile.name, "Local alias");
    assert_eq!(
        profile.hostname.as_deref(),
        Some("isolapurr-usb-hub-aabbcc001122")
    );
    assert_eq!(
        profile
            .transports
            .as_ref()
            .and_then(|transports| transports.local_usb_port_path.as_deref()),
        Some("/dev/cu.usbmodem101")
    );
}

#[test]
fn migrated_profile_merges_cache_without_overwriting_local_alias_or_transports() {
    let mut registry = HardwareRegistry {
        schema_version: STORAGE_SCHEMA_VERSION,
        devices: vec![DeviceProfile {
            id: "aabbcc001122".to_string(),
            name: "Local alias".to_string(),
            hostname: Some("isolapurr-usb-hub-aabbcc001122".to_string()),
            device_name_cache: None,
            transports: Some(DeviceProfileTransports {
                http_base_url: Some("http://192.168.1.42".to_string()),
                local_usb_port_path: Some("/dev/cu.usbmodem101".to_string()),
                web_serial_label: None,
            }),
            legacy_transport: None,
            identity: None,
            last_seen_at: Some(1),
        }],
    };

    merge_migrated_profile(
        &mut registry,
        DeviceProfile {
            id: "aabbcc001122".to_string(),
            name: "Stale browser name".to_string(),
            hostname: Some("isolapurr-usb-hub-aabbcc001122".to_string()),
            device_name_cache: Some(DeviceNameCache::Value("Studio 猫".to_string())),
            transports: Some(DeviceProfileTransports {
                http_base_url: Some("http://192.168.1.42".to_string()),
                local_usb_port_path: None,
                web_serial_label: Some("ESP32-S3".to_string()),
            }),
            legacy_transport: None,
            identity: None,
            last_seen_at: Some(2),
        },
    );

    let profile = &registry.devices[0];
    assert_eq!(profile.name, "Local alias");
    assert_eq!(
        profile.device_name_cache,
        Some(DeviceNameCache::Value("Studio 猫".to_string()))
    );
    assert_eq!(
        profile
            .transports
            .as_ref()
            .and_then(|transports| transports.local_usb_port_path.as_deref()),
        Some("/dev/cu.usbmodem101")
    );
    assert_eq!(
        profile
            .transports
            .as_ref()
            .and_then(|transports| transports.web_serial_label.as_deref()),
        Some("ESP32-S3")
    );
}

#[test]
fn migrated_profile_preserves_existing_confirmed_fields() {
    let mut registry = HardwareRegistry {
        schema_version: STORAGE_SCHEMA_VERSION,
        devices: vec![DeviceProfile {
            id: "aabbcc001122".to_string(),
            name: "Local alias".to_string(),
            hostname: Some("isolapurr-usb-hub-aabbcc001122".to_string()),
            device_name_cache: Some(DeviceNameCache::Value("Hardware name".to_string())),
            transports: Some(DeviceProfileTransports {
                http_base_url: Some("http://192.168.1.42".to_string()),
                local_usb_port_path: Some("/dev/cu.usbmodem101".to_string()),
                web_serial_label: None,
            }),
            legacy_transport: None,
            identity: Some(DeviceIdentity {
                device_id: Some("aabbcc001122".to_string()),
                mac: Some("1c:db:d4:85:6a:14".to_string()),
            }),
            last_seen_at: Some(3),
        }],
    };

    merge_migrated_profile(
        &mut registry,
        DeviceProfile {
            id: "aabbcc001122".to_string(),
            name: "Stale browser name".to_string(),
            hostname: Some("stale.example".to_string()),
            device_name_cache: Some(DeviceNameCache::Value("Stale browser name".to_string())),
            transports: Some(DeviceProfileTransports {
                http_base_url: Some("http://192.168.1.99".to_string()),
                local_usb_port_path: Some("/dev/cu.usbmodem999".to_string()),
                web_serial_label: Some("Stale browser transport".to_string()),
            }),
            legacy_transport: None,
            identity: Some(DeviceIdentity {
                device_id: Some("aabbcc001122".to_string()),
                mac: Some("00:00:00:00:00:00".to_string()),
            }),
            last_seen_at: Some(4),
        },
    );

    let profile = &registry.devices[0];
    assert_eq!(
        profile.hostname.as_deref(),
        Some("isolapurr-usb-hub-aabbcc001122")
    );
    assert_eq!(
        profile.device_name_cache,
        Some(DeviceNameCache::Value("Hardware name".to_string()))
    );
    assert_eq!(
        profile
            .transports
            .as_ref()
            .and_then(|transports| transports.http_base_url.as_deref()),
        Some("http://192.168.1.42")
    );
    assert_eq!(
        profile
            .transports
            .as_ref()
            .and_then(|transports| transports.local_usb_port_path.as_deref()),
        Some("/dev/cu.usbmodem101")
    );
    assert_eq!(
        profile
            .transports
            .as_ref()
            .and_then(|transports| transports.web_serial_label.as_deref()),
        Some("Stale browser transport")
    );
    assert_eq!(
        profile
            .identity
            .as_ref()
            .and_then(|identity| identity.mac.as_deref()),
        Some("1c:db:d4:85:6a:14")
    );
}
