use super::*;

#[test]
fn display_name_normalization_trims_only_at_the_client_boundary() {
    assert_eq!(
        normalize_device_display_name("  Studio 猫  ").unwrap(),
        "Studio 猫"
    );
    assert!(normalize_device_display_name("猫".repeat(17).as_str()).is_err());
    assert!(normalize_device_display_name("line\nname").is_err());
}

#[test]
fn redacts_nested_sensitive_fields() {
    let value = json!({
        "ssid": "bench",
        "psk": "secret",
        "nested": {"token": "abc", "ok": true},
    });
    let redacted = redact_sensitive(&value);
    assert_eq!(redacted["psk"], "<redacted>");
    assert_eq!(redacted["nested"]["token"], "<redacted>");
    assert_eq!(redacted["nested"]["ok"], true);
}

#[test]
fn prunes_stale_usb_devices_after_scan() {
    let mut inner = DevdState::default();
    reconcile_scanned_usb_devices(
        &mut inner,
        vec![UsbTarget {
            port_path: "/dev/cu.usbmodem101".to_string(),
            label: "ESP32-S3 USB JTAG".to_string(),
            vendor_id: Some(0x303a),
            product_id: Some(0x1001),
            serial_number: None,
        }],
    );
    assert!(inner.devices.contains_key("usb--dev-cu-usbmodem101"));

    reconcile_scanned_usb_devices(&mut inner, Vec::new());
    assert!(!inner.devices.contains_key("usb--dev-cu-usbmodem101"));
}

#[test]
fn scan_keeps_http_profile_when_usb_channel_disappears() {
    let mut inner = DevdState::default();
    inner.devices.insert(
        "combo".to_string(),
        DeviceRecord {
            id: "combo".to_string(),
            display_name: "Bench Hub".to_string(),
            connection: "available".to_string(),
            usb: Some(UsbTarget {
                port_path: "/dev/cu.usbmodem101".to_string(),
                label: "ESP32-S3 USB JTAG".to_string(),
                vendor_id: Some(0x303a),
                product_id: Some(0x1001),
                serial_number: None,
            }),
            http: Some(HttpTarget {
                base_url: "http://isolapurr.local".to_string(),
            }),
            identity: None,
            session: DeviceSession::default(),
        },
    );

    reconcile_scanned_usb_devices(&mut inner, Vec::new());
    let device = inner.devices.get("combo").expect("profile remains");
    assert!(device.usb.is_none());
    assert_eq!(device.connection, "unavailable");
}

#[test]
fn dedupes_macos_tty_cu_pairs_and_prefers_cu() {
    let targets = dedupe_usb_serial_device_pairs(vec![
        UsbTarget {
            port_path: "/dev/tty.usbmodem101".to_string(),
            label: "ESP32-S3 USB JTAG".to_string(),
            vendor_id: Some(0x303a),
            product_id: Some(0x1001),
            serial_number: None,
        },
        UsbTarget {
            port_path: "/dev/cu.usbmodem101".to_string(),
            label: "ESP32-S3 USB JTAG".to_string(),
            vendor_id: Some(0x303a),
            product_id: Some(0x1001),
            serial_number: None,
        },
    ]);

    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].port_path, "/dev/cu.usbmodem101");
}

#[test]
fn upsert_profile_preserves_existing_identity_when_incoming_omits_it() {
    let mut registry = HardwareRegistry {
        schema_version: STORAGE_SCHEMA_VERSION,
        devices: vec![DeviceProfile {
            id: "aabbcc001122".to_string(),
            name: "Bench".to_string(),
            hostname: None,
            device_name_cache: None,
            transports: Some(DeviceProfileTransports {
                http_base_url: None,
                local_usb_port_path: Some("/dev/cu.usbmodem101".to_string()),
                web_serial_label: None,
            }),
            legacy_transport: None,
            identity: Some(DeviceIdentity {
                device_id: Some("aabbcc001122".to_string()),
                mac: Some("AA:BB:CC:DD:EE:FF".to_string()),
            }),
            last_seen_at: Some(1),
        }],
    };

    upsert_profile(
        &mut registry,
        DeviceProfile {
            id: "aabbcc001122".to_string(),
            name: "Bench renamed".to_string(),
            hostname: None,
            device_name_cache: None,
            transports: Some(DeviceProfileTransports {
                http_base_url: None,
                local_usb_port_path: Some("/dev/cu.usbmodem101".to_string()),
                web_serial_label: None,
            }),
            legacy_transport: None,
            identity: None,
            last_seen_at: Some(2),
        },
    );

    assert_eq!(registry.devices[0].name, "Bench renamed");
    assert_eq!(
        registry.devices[0]
            .identity
            .as_ref()
            .and_then(|identity| identity.device_id.as_deref()),
        Some("aabbcc001122")
    );
}

#[test]
fn upsert_profile_preserves_name_cache_when_incoming_profile_omits_it() {
    let mut registry = HardwareRegistry {
        schema_version: STORAGE_SCHEMA_VERSION,
        devices: vec![DeviceProfile {
            id: "aabbcc001122".to_string(),
            name: "Bench".to_string(),
            hostname: None,
            device_name_cache: Some(DeviceNameCache::Value("Studio 猫".to_string())),
            transports: Some(DeviceProfileTransports {
                http_base_url: None,
                local_usb_port_path: Some("/dev/cu.usbmodem101".to_string()),
                web_serial_label: None,
            }),
            legacy_transport: None,
            identity: None,
            last_seen_at: Some(1),
        }],
    };
    upsert_profile(
        &mut registry,
        DeviceProfile {
            id: "aabbcc001122".to_string(),
            name: "Bench renamed".to_string(),
            hostname: None,
            device_name_cache: None,
            transports: None,
            legacy_transport: None,
            identity: None,
            last_seen_at: Some(2),
        },
    );
    assert_eq!(
        registry.devices[0].device_name_cache,
        Some(DeviceNameCache::Value("Studio 猫".to_string()))
    );
}

#[test]
fn web_storage_exports_canonical_transports() {
    let registry = HardwareRegistry {
        schema_version: STORAGE_SCHEMA_VERSION,
        devices: vec![DeviceProfile {
            id: "f293cc9c139e".to_string(),
            name: "Bench Hub".to_string(),
            hostname: None,
            device_name_cache: None,
            transports: Some(DeviceProfileTransports {
                http_base_url: Some("http://isolapurr-usb-hub-f293cc9c139e.local".to_string()),
                local_usb_port_path: Some("/dev/cu.usbmodem21221401".to_string()),
                web_serial_label: None,
            }),
            legacy_transport: None,
            identity: Some(DeviceIdentity {
                device_id: Some("f293cc9c139e".to_string()),
                mac: Some("1c:db:d4:85:6a:14".to_string()),
            }),
            last_seen_at: Some(11),
        }],
    };

    let devices = web_storage_devices(&registry);

    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0]["id"], "f293cc9c139e");
    assert_eq!(devices[0]["name"], "Bench Hub");
    assert_eq!(
        devices[0]["baseUrl"],
        "http://isolapurr-usb-hub-f293cc9c139e.local"
    );
    assert_eq!(
        devices[0]["transports"]["httpBaseUrl"],
        "http://isolapurr-usb-hub-f293cc9c139e.local"
    );
    assert_eq!(
        devices[0]["transports"]["localUsbPortPath"],
        "/dev/cu.usbmodem21221401"
    );
}

#[test]
fn web_storage_exports_name_cache_for_browser_profile_migration() {
    let profile = DeviceProfile {
        id: "f293cc9c139e".to_string(),
        name: "Bench Hub".to_string(),
        hostname: None,
        device_name_cache: Some(DeviceNameCache::Unset),
        transports: Some(DeviceProfileTransports {
            http_base_url: Some("http://192.168.1.42".to_string()),
            local_usb_port_path: None,
            web_serial_label: None,
        }),
        legacy_transport: None,
        identity: None,
        last_seen_at: None,
    };
    let device = web_storage_devices(&HardwareRegistry {
        schema_version: STORAGE_SCHEMA_VERSION,
        devices: vec![profile],
    })
    .remove(0);
    assert_eq!(device["deviceNameCache"]["state"], "unset");
}

#[test]
fn legacy_transport_profiles_migrate_to_transports_shape() {
    let mut registry: HardwareRegistry = serde_json::from_value(json!({
        "schema_version": 1,
        "devices": [
            {
                "id": "aabbcc001122",
                "name": "Legacy USB",
                "transport": {
                    "kind": "usb",
                    "device_id": "usb--dev-cu-usbmodem101"
                },
                "identity": {
                    "deviceId": "aabbcc001122"
                }
            }
        ]
    }))
    .expect("legacy registry should deserialize");

    let changed = sanitize_registry(&mut registry);

    assert!(changed);
    assert_eq!(registry.devices.len(), 1);
    let migrated = &registry.devices[0];
    assert_eq!(migrated.id, "aabbcc001122");
    assert_eq!(
        migrated
            .transports
            .as_ref()
            .and_then(|transports| transports.local_usb_port_path.as_deref()),
        Some("/dev/cu.usbmodem101")
    );
}

#[test]
fn legacy_profiles_rekey_from_identity_or_canonical_hostname() {
    let mut registry: HardwareRegistry = serde_json::from_value(json!({
        "schema_version": 1,
        "devices": [
            {
                "id": "bench-hub",
                "name": "Legacy Identity",
                "transport": {
                    "kind": "usb",
                    "device_id": "usb--dev-cu-usbmodem101"
                },
                "identity": {
                    "deviceId": "aabbcc001122"
                }
            },
            {
                "id": "bench-lan",
                "name": "Legacy LAN",
                "transport": {
                    "kind": "http",
                    "base_url": "http://isolapurr-usb-hub-ddeeffaabbcc.local"
                }
            }
        ]
    }))
    .expect("legacy registry should deserialize");

    let changed = sanitize_registry(&mut registry);

    assert!(changed);
    assert_eq!(registry.devices.len(), 2);
    assert!(
        registry
            .devices
            .iter()
            .any(|device| device.id == "aabbcc001122")
    );
    assert!(
        registry
            .devices
            .iter()
            .any(|device| device.id == "ddeeffaabbcc")
    );
}

#[test]
fn validates_catalog_shape() {
    let catalog = FirmwareCatalog {
        schema_version: "1".to_string(),
        artifacts: vec![FirmwareArtifact {
            artifact_id: "app".to_string(),
            target: "esp32s3_app".to_string(),
            version: "v1".to_string(),
            git_sha: None,
            build_id: None,
            files: vec![FirmwareFile {
                kind: "app_bin".to_string(),
                path: "app.bin".to_string(),
                sha256: "a".repeat(64),
                size: 1,
                flash_address: Some(DEFAULT_FLASH_ADDRESS),
            }],
            compiled_profile: None,
            compatible_hardware: None,
        }],
    };
    assert!(validate_catalog_shape(&catalog).is_empty());
}

#[test]
fn rejects_wrong_app_address() {
    let catalog = FirmwareCatalog {
        schema_version: "1".to_string(),
        artifacts: vec![FirmwareArtifact {
            artifact_id: "app".to_string(),
            target: "esp32s3_app".to_string(),
            version: "v1".to_string(),
            git_sha: None,
            build_id: None,
            files: vec![FirmwareFile {
                kind: "app_bin".to_string(),
                path: "app.bin".to_string(),
                sha256: "a".repeat(64),
                size: 1,
                flash_address: Some(0),
            }],
            compiled_profile: None,
            compatible_hardware: None,
        }],
    };
    assert!(!validate_catalog_shape(&catalog).is_empty());
}

#[test]
fn rejects_wrong_full_image_address() {
    let catalog = FirmwareCatalog {
        schema_version: "1".to_string(),
        artifacts: vec![FirmwareArtifact {
            artifact_id: "full".to_string(),
            target: "esp32s3_full".to_string(),
            version: "v1".to_string(),
            git_sha: None,
            build_id: None,
            files: vec![FirmwareFile {
                kind: "full_image".to_string(),
                path: "full.bin".to_string(),
                sha256: "a".repeat(64),
                size: 1,
                flash_address: Some(DEFAULT_FLASH_ADDRESS),
            }],
            compiled_profile: None,
            compatible_hardware: None,
        }],
    };
    assert!(!validate_catalog_shape(&catalog).is_empty());
}

#[test]
fn validates_expected_device_identity() {
    let info = json!({
        "ok": true,
        "result": {
            "device": {
                "device_id": "aabbcc001122",
                "mac": "AA:BB:CC:DD:EE:FF"
            }
        }
    });
    validate_device_identity(
        &info,
        &DeviceIdentity {
            device_id: Some("aabbcc001122".to_string()),
            mac: Some("aa:bb:cc:dd:ee:ff".to_string()),
        },
    )
    .expect("identity should match");
}

#[test]
fn validates_project_firmware_name_and_version() {
    let info = json!({
        "ok": true,
        "result": {
            "device": {
                "firmware": {
                    "name": "isolapurr-usb-hub",
                    "version": "0.1.0"
                }
            }
        }
    });
    validate_project_firmware(&info).expect("project firmware should pass");
}

#[test]
fn requires_explicit_identify_capability() {
    let supported = json!({"result": {"capabilities": {"identify": true}}});
    validate_identify_capability(&supported).expect("identify capability should pass");

    let missing = json!({"result": {"capabilities": {}}});
    assert!(validate_identify_capability(&missing).is_err());

    let disabled = json!({"capabilities": {"identify": false}});
    assert!(validate_identify_capability(&disabled).is_err());
}

#[test]
fn rejects_non_project_or_incompatible_firmware() {
    let wrong_name = json!({
        "result": {
            "device": {
                "firmware": {
                    "name": "other",
                    "version": "0.1.0"
                }
            }
        }
    });
    assert!(validate_project_firmware(&wrong_name).is_err());

    let old_version = json!({
        "result": {
            "device": {
                "firmware": {
                    "name": "isolapurr-usb-hub",
                    "version": "0.0.1"
                }
            }
        }
    });
    assert!(validate_project_firmware(&old_version).is_err());

    let firmware = project_firmware_metadata(&old_version).expect("firmware metadata");
    validate_project_firmware_name(firmware).expect("upgrade path accepts old project firmware");
}

#[test]
fn rejects_mismatched_device_identity() {
    let info = json!({"result": {"device": {"device_id": "aabbcc001122"}}});
    assert!(
        validate_device_identity(
            &info,
            &DeviceIdentity {
                device_id: Some("ddeeffaabbcc".to_string()),
                mac: None,
            },
        )
        .is_err()
    );
}

#[test]
fn matches_wifi_set_verification_shape() {
    let value = json!({
        "ok": true,
        "result": {
            "configured": true,
            "ssid": "Ivan",
            "state": "connected"
        }
    });
    assert!(wifi_matches_expected_ssid(&value, "Ivan"));
    assert!(!wifi_matches_expected_ssid(&value, "Other"));
}

#[test]
fn import_accepts_exported_profiles_shape() {
    let req = StorageImportRequest {
        devices: vec![json!({
            "id": "f293cc9c139e",
            "name": "Web device",
            "baseUrl": "http://192.168.1.42",
            "transports": {
                "localUsbPortPath": "/dev/cu.usbmodem101"
            }
        })],
        profiles: vec![DeviceProfile {
            id: "f293cc9c139e".to_string(),
            name: "CLI device".to_string(),
            hostname: None,
            device_name_cache: None,
            transports: Some(DeviceProfileTransports {
                http_base_url: None,
                local_usb_port_path: Some("/dev/cu.usbmodem101".to_string()),
                web_serial_label: None,
            }),
            legacy_transport: None,
            identity: None,
            last_seen_at: Some(1),
        }],
        settings: Some(StorageSettings {
            theme: "isolapurr-dark".to_string(),
        }),
    };
    let profiles = parse_import_profiles(&req).expect("profiles should be preferred when exported");

    assert_eq!(
        req.settings
            .as_ref()
            .map(|settings| settings.theme.as_str()),
        Some("isolapurr-dark")
    );
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].id, "f293cc9c139e");

    let devices = parse_import_profiles(&StorageImportRequest {
        devices: vec![json!({
            "id": "f293cc9c139e",
            "name": "Web device",
            "baseUrl": "http://192.168.1.42",
            "transports": {
                "localUsbPortPath": "/dev/cu.usbmodem101"
            }
        })],
        profiles: vec![],
        settings: None,
    })
    .expect("web devices should import");

    assert_eq!(devices[0].id, "f293cc9c139e");
    assert_eq!(
        devices[0]
            .transports
            .as_ref()
            .and_then(|transports| transports.local_usb_port_path.as_deref()),
        Some("/dev/cu.usbmodem101")
    );
    assert_eq!(devices[0].http_base_url(), Some("http://192.168.1.42"));
}

#[test]
fn api_url_accepts_bare_host_and_joins_paths() {
    let url = api_url("192.168.31.224", "/api/v1/pd-diagnostics").expect("url should parse");
    assert_eq!(url.as_str(), "http://192.168.31.224/api/v1/pd-diagnostics");
}

#[test]
fn import_canonicalizes_bare_http_host_urls() {
    let devices = parse_import_profiles(&StorageImportRequest {
        devices: vec![json!({
            "id": "f293cc9c139e",
            "name": "Bare host",
            "baseUrl": "192.168.31.224"
        })],
        profiles: vec![],
        settings: None,
    })
    .expect("bare host import should normalize");

    assert_eq!(devices[0].http_base_url(), Some("http://192.168.31.224"));
}

#[test]
fn import_blank_http_base_url_falls_back_to_default_local_target() {
    let devices = parse_import_profiles(&StorageImportRequest {
        devices: vec![json!({
            "id": "f293cc9c139e",
            "name": "Blank host",
            "baseUrl": "   "
        })],
        profiles: vec![],
        settings: None,
    })
    .expect("blank host import should still normalize");

    assert_eq!(
        devices[0].http_base_url(),
        Some("http://isolapurr-usb-hub-f293cc9c139e.local")
    );
}

#[test]
fn import_migrates_legacy_profile_transports() {
    let req: StorageImportRequest = serde_json::from_value(json!({
        "profiles": [
            {
                "id": "aabbcc001122",
                "name": "Legacy USB",
                "transport": {
                    "kind": "usb",
                    "device_id": "usb--dev-cu-usbmodem101"
                }
            }
        ]
    }))
    .expect("legacy import request should deserialize");

    let profiles = parse_import_profiles(&req).expect("legacy profiles should import");

    assert_eq!(profiles.len(), 1);
    assert_eq!(
        profiles[0]
            .transports
            .as_ref()
            .and_then(|transports| transports.local_usb_port_path.as_deref()),
        Some("/dev/cu.usbmodem101")
    );
    assert!(profiles[0].legacy_transport.is_none());
}

#[test]
fn import_migrates_legacy_localstorage_pseudo_urls() {
    let devices = parse_import_profiles(&StorageImportRequest {
        devices: vec![
            json!({
                "id": "aabbcc001122",
                "name": "Legacy Local USB",
                "baseUrl": "isolapurr-devd://usb--dev-cu-usbmodem21221401"
            }),
            json!({
                "id": "bbccdd001122",
                "name": "Legacy Web Serial",
                "baseUrl": "webserial://ESP32-S3 USB JTAG"
            }),
        ],
        profiles: vec![],
        settings: None,
    })
    .expect("legacy web devices should import");

    assert_eq!(
        devices[0]
            .transports
            .as_ref()
            .and_then(|transports| transports.local_usb_port_path.as_deref()),
        Some("/dev/cu.usbmodem21221401")
    );
    assert_eq!(
        devices[1]
            .transports
            .as_ref()
            .and_then(|transports| transports.web_serial_label.as_deref()),
        Some("ESP32-S3 USB JTAG")
    );
    assert!(
        devices
            .iter()
            .all(|device| device.http_base_url().is_none())
    );
}

#[cfg(unix)]
#[tokio::test]
async fn ipc_serves_jsonl_requests_over_unix_socket() {
    let temp = tempfile::tempdir().expect("temp dir");
    let endpoint = temp.path().join("devd.sock");
    let endpoint_string = endpoint.to_string_lossy().to_string();
    let task = tokio::spawn({
        let endpoint = endpoint_string.clone();
        async move { serve_ipc(IpcConfig::new(endpoint)).await }
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut last_error = None;
    let result = loop {
        match ipc_call(&endpoint_string, "devd.health", json!({})).await {
            Ok(value) => break value,
            Err(err) if Instant::now() < deadline => {
                last_error = Some(err);
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            Err(err) => panic!(
                "IPC health failed: {err}; last={}",
                last_error
                    .as_ref()
                    .map(ToString::to_string)
                    .unwrap_or_else(|| "none".to_string())
            ),
        }
    };
    task.abort();
    assert_eq!(result["ok"], true);
}

#[cfg(unix)]
#[tokio::test]
async fn ipc_daemon_exits_after_idle_timeout() {
    let temp = tempfile::tempdir().expect("temp dir");
    let endpoint = temp.path().join("devd.sock");
    let endpoint_string = endpoint.to_string_lossy().to_string();
    let task = tokio::spawn({
        let endpoint = endpoint_string.clone();
        async move {
            serve_ipc(IpcConfig::new(endpoint).with_idle_timeout(Some(Duration::from_millis(100))))
                .await
        }
    });

    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if endpoint.exists() {
            break;
        }
        if Instant::now() >= deadline {
            panic!("IPC socket was not created");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let result = ipc_call(&endpoint_string, "devd.health", json!({}))
        .await
        .expect("health should pass");
    assert_eq!(result["ok"], true);

    tokio::time::timeout(Duration::from_secs(2), task)
        .await
        .expect("daemon should stop after idle timeout")
        .expect("join should pass")
        .expect("serve should exit cleanly");
    assert!(!endpoint.exists());
}
