#[cfg(test)]
mod power_output_tests {
    use super::*;

    #[test]
    fn device_name_mutation_response_maps_value_and_unset_cache_states() {
        assert_eq!(
            device_name_cache_from_mutation(&json!({
                "result": { "display_name": "Bench 猫" }
            })),
            Some(DeviceNameCache::Value("Bench 猫".to_string()))
        );
        assert_eq!(
            device_name_cache_from_mutation(&json!({
                "display_name": null
            })),
            Some(DeviceNameCache::Unset)
        );
        assert_eq!(
            device_name_cache_from_mutation(&json!({
                "device": { "display_name": "Read from info" }
            })),
            Some(DeviceNameCache::Value("Read from info".to_string()))
        );
        assert_eq!(
            device_name_cache_from_mutation(&json!({
                "device": { "display_name": null }
            })),
            Some(DeviceNameCache::Unset)
        );
    }

    #[test]
    fn device_name_selector_can_extract_canonical_id_from_info() {
        assert_eq!(
            device_id_from_info(&json!({
                "device": {"device_id": "aabbccddeeff"}
            })),
            Some("aabbccddeeff".to_string())
        );
        assert_eq!(
            device_id_from_info(&json!({
                "result": {"device": {"device_id": "001122334455"}}
            })),
            Some("001122334455".to_string())
        );
    }

    #[test]
    fn ensure_success_envelope_rejects_jsonl_ok_false() {
        let value = json!({
            "ok": false,
            "error": {"message": "port is locked"}
        });
        let err = ensure_success_envelope(&value).expect_err("ok=false should fail");
        assert!(err.to_string().contains("port is locked"));
    }

    #[test]
    fn ensure_success_envelope_ignores_non_envelope_output() {
        ensure_success_envelope(&json!({"devices": []})).expect("list output should pass");
        ensure_success_envelope(&json!({"ok": true})).expect("ok=true should pass");
    }

    #[test]
    fn human_output_renders_hardware_available_sections() {
        let output = json!({
            "path": "/tmp/devices.json",
            "saved": [{
                "id": "aabbcc001122",
                "name": "Bench Hub",
                "transports": {
                    "localUsbPortPath": "/dev/cu.usbmodem101"
                }
            }],
            "devd": {
                "devices": [{
                    "id": "usb--dev-cu-usbmodem101",
                    "displayName": "ESP32-S3 USB JTAG",
                    "connection": "available"
                }]
            }
        });

        let rendered = format_human_output(&output);
        assert!(rendered.contains("Registry: /tmp/devices.json"));
        assert!(rendered.contains("Saved devices:"));
        assert!(rendered.contains("- Bench Hub (aabbcc001122) usb:/dev/cu.usbmodem101"));
        assert!(rendered.contains("Local devd devices:"));
        assert!(rendered.contains("- ESP32-S3 USB JTAG (usb--dev-cu-usbmodem101) - available"));
    }

    #[test]
    fn input_pd_body_renders_state_instead_of_a_bare_ok() {
        let output = json!({
            "manual": true,
            "target": { "protocol": "pps", "voltage_mv": 9000, "current_ma": 0 },
            "contract": { "protocol": "fixed", "voltage_mv": 12000 },
            "keepaliveCount": 7,
            "refreshFailures": 0,
            "sourcePdos": [
                { "kind": "fixed", "voltage_mv": 9000, "max_ma": 3000 },
                { "kind": "pps", "min_mv": 3300, "max_mv": 21000, "max_ma": 5000 },
            ],
        });

        let rendered = format_human_output(&output);
        assert!(rendered.contains("mode:      manual"), "{rendered}");
        assert!(
            rendered.contains("target:    pps 9000 mV / highest"),
            "{rendered}"
        );
        assert!(rendered.contains("contract:  fixed 12000 mV"), "{rendered}");
        assert!(rendered.contains("keepalive: 7"), "{rendered}");
        assert!(rendered.contains("fixed 9000 mV / 3000 mA"), "{rendered}");
        assert!(
            rendered.contains("pps   3300-21000 mV / 5000 mA"),
            "{rendered}"
        );
        assert_ne!(rendered.trim(), "ok");
    }

    #[test]
    fn maps_http_port_mutation_endpoints() {
        let (_, path, body) = map_http_endpoint(Method::POST, "/identify", None)
            .expect("identify endpoint should map");
        assert_eq!(path, "/api/v1/identify");
        assert!(body.is_none());

        let (_, path, body) =
            map_http_endpoint(Method::POST, "/ports/port_a/power?enabled=false", None)
                .expect("power endpoint should map");
        assert_eq!(path, "/api/v1/ports/port_a/power?enabled=0");
        assert!(body.is_none());

        let (_, path, body) =
            map_http_endpoint(Method::POST, "/ports/port_c/power?enabled=true", None)
                .expect("power enable endpoint should map");
        assert_eq!(path, "/api/v1/ports/port_c/power?enabled=1");
        assert!(body.is_none());
        assert!(
            map_http_endpoint(Method::POST, "/ports/port_c/power?enabled=maybe", None).is_err()
        );

        let (_, path, body) =
            map_http_endpoint(Method::POST, "/ports/port_c/data?connected=false", None)
                .expect("data endpoint should map");
        assert_eq!(path, "/api/v1/ports/port_c/data?connected=0");
        assert!(body.is_none());

        let (_, path, _) = map_http_endpoint(Method::POST, "/ports/port_c/replug", None)
            .expect("replug endpoint should map");
        assert_eq!(path, "/api/v1/ports/port_c/actions/replug");

        let (_, path, body) =
            map_http_endpoint(Method::POST, "/hub/route", Some(json!({"route": "mcu"})))
                .expect("route endpoint should map");
        assert_eq!(path, "/api/v1/hub/usb-c-downstream-route?route=mcu");
        assert!(body.is_none());

        let (_, path, body) = map_http_endpoint(
            Method::POST,
            "/settings/reset",
            Some(json!({"scope": "other"})),
        )
        .expect("settings reset endpoint should map");
        assert_eq!(path, "/api/v1/settings/reset?scope=other");
        assert!(body.is_none());

        let (_, path, body) = map_http_endpoint(
            Method::POST,
            "/settings/reset",
            Some(json!({"scope": "other", "owner": 42})),
        )
        .expect("settings reset endpoint with owner should map");
        assert_eq!(path, "/api/v1/settings/reset?scope=other&owner=42");
        assert!(body.is_none());

        let (_, path, body) = map_http_endpoint(Method::GET, "/power/idle-bias", None)
            .expect("idle-bias show endpoint should map");
        assert_eq!(path, "/api/v1/power/idle-bias");
        assert!(body.is_none());

        let (_, path, body) = map_http_endpoint(
            Method::PUT,
            "/power/idle-bias?owner=9",
            Some(json!({"correction_enabled": true})),
        )
        .expect("idle-bias set endpoint should map");
        assert_eq!(path, "/api/v1/power/idle-bias?owner=9");
        assert_eq!(body, Some(json!({"correction_enabled": true})));

        let (_, path, body) = map_http_endpoint(Method::POST, "/power/idle-bias/run?owner=9", None)
            .expect("idle-bias run endpoint should map");
        assert_eq!(path, "/api/v1/power/idle-bias/run?owner=9");
        assert!(body.is_none());

        let (_, path, body) = map_http_endpoint(
            Method::POST,
            "/power/runtime?owner=9",
            Some(json!({"action": "output", "enabled": false})),
        )
        .expect("runtime endpoint should map");
        assert_eq!(path, "/api/v1/power/runtime?owner=9");
        assert_eq!(body, Some(json!({"action": "output", "enabled": false})));

        let (_, path, body) = map_http_endpoint(
            Method::PUT,
            "/power/runtime?owner=9",
            Some(json!({"action": "discharge", "enabled": true})),
        )
        .expect("runtime put endpoint should map");
        assert_eq!(path, "/api/v1/power/runtime?owner=9");
        assert_eq!(body, Some(json!({"action": "discharge", "enabled": true})));

        let (_, path, body) = map_http_endpoint(Method::GET, "/settings/name", None)
            .expect("device name show endpoint should map to info");
        assert_eq!(path, "/api/v1/info");
        assert!(body.is_none());

        let (_, path, body) = map_http_endpoint(
            Method::PUT,
            "/settings/name",
            Some(json!({"name": "Studio 猫"})),
        )
        .expect("device name set endpoint should map");
        assert_eq!(path, "/api/v1/settings/name");
        assert_eq!(body, Some(json!({"name": "Studio 猫"})));

        let (_, path, body) = map_http_endpoint(Method::DELETE, "/settings/name", None)
            .expect("device name clear endpoint should map");
        assert_eq!(path, "/api/v1/settings/name");
        assert!(body.is_none());
    }

    #[test]
    fn maps_devd_device_endpoints_to_ipc_methods() {
        let (method, params) = map_devd_ipc_endpoint(
            Method::POST,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/identify",
            None,
        )
        .expect("identify endpoint should map");
        assert_eq!(method, "device.identify");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");

        let (method, params) = map_devd_ipc_endpoint(
            Method::POST,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/ports/port_a/power?enabled=false",
            None,
        )
        .expect("power endpoint should map");
        assert_eq!(method, "device.port.power");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");
        assert_eq!(params["port"], "port_a");
        assert_eq!(params["enabled"], false);

        let (method, params) = map_devd_ipc_endpoint(
            Method::POST,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/ports/port_c/data?connected=1",
            None,
        )
        .expect("data endpoint should map");
        assert_eq!(method, "device.port.data_set");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");
        assert_eq!(params["port"], "port_c");
        assert_eq!(params["connected"], true);

        let (method, params) = map_devd_ipc_endpoint(
            Method::POST,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/hub/route",
            Some(json!({"route": "mcu"})),
        )
        .expect("route endpoint should map");
        assert_eq!(method, "device.hub.route_set");
        assert_eq!(params["route"], "mcu");

        let (method, params) = map_devd_ipc_endpoint(
            Method::PUT,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/power/config?owner=7",
            Some(json!({"hardware": "legacy-hardware", "capability": {"power_watts": 100}})),
        )
        .expect("power config set endpoint should map");
        assert_eq!(method, "device.power.config_set");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");
        assert_eq!(params["owner"], 7);
        assert_eq!(params["config"]["hardware"], "legacy-hardware");
        assert_eq!(params["config"]["capability"]["power_watts"], 100);

        let (method, params) = map_devd_ipc_endpoint(
            Method::PUT,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/power/idle-bias?owner=11",
            Some(json!({"correction_enabled": true})),
        )
        .expect("idle-bias set endpoint should map");
        assert_eq!(method, "device.power.idle_bias_set");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");
        assert_eq!(params["owner"], 11);
        assert_eq!(params["correction_enabled"], true);

        let (method, params) = map_devd_ipc_endpoint(
            Method::POST,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/power/idle-bias/run?owner=11",
            None,
        )
        .expect("idle-bias run endpoint should map");
        assert_eq!(method, "device.power.idle_bias_run");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");
        assert_eq!(params["owner"], 11);

        let (method, params) = map_devd_ipc_endpoint(
            Method::POST,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/settings/reset",
            Some(json!({"scope": "wifi", "owner": 9})),
        )
        .expect("settings reset endpoint should map");
        assert_eq!(method, "device.settings.reset");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");
        assert_eq!(params["scope"], "wifi");
        assert_eq!(params["owner"], 9);

        let (method, params) = map_devd_ipc_endpoint(
            Method::PUT,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/settings/name",
            Some(json!({"name": "Studio 猫"})),
        )
        .expect("device name set endpoint should map");
        assert_eq!(method, "device.settings.name.set");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");
        assert_eq!(params["name"], "Studio 猫");

        let (method, params) = map_devd_ipc_endpoint(
            Method::DELETE,
            "/api/v1/devices/usb--dev-cu-usbmodem21221401/settings/name",
            None,
        )
        .expect("device name clear endpoint should map");
        assert_eq!(method, "device.settings.name.clear");
        assert_eq!(params["device_id"], "usb--dev-cu-usbmodem21221401");
    }

    #[test]
    fn cli_uses_ipc_instead_of_devd_http_flag() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "--ipc",
            "/tmp/isolapurr-test.sock",
            "--no-auto-start",
            "devices",
        ])
        .expect("ipc flags should parse");
        assert_eq!(cli.ipc, "/tmp/isolapurr-test.sock");
        assert!(cli.no_auto_start);

        let err = Cli::try_parse_from(["isolapurr", "--devd", "http://127.0.0.1:51200", "devices"])
            .expect_err("legacy devd HTTP flag must not parse");
        assert!(err.to_string().contains("unexpected argument"));
    }

    #[test]
    fn api_selector_normalizes_bare_http_urls_for_power_commands() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "--json",
            "power",
            "show",
            "--url",
            "192.168.31.224",
        ])
        .expect("power show should parse with bare host");
        let Command::Power {
            command: PowerCommand::Show(selector),
        } = cli.command
        else {
            panic!("expected power show command");
        };
        assert_eq!(selector.url.as_deref(), Some("192.168.31.224"));
    }

    #[test]
    fn status_cli_parses_device_id_and_url_selectors() {
        let by_id = Cli::try_parse_from(["isolapurr", "status", "--device-id", "aabbccddeeff"])
            .expect("status by device-id should parse");
        assert!(matches!(
            by_id.command,
            Command::Status(ApiSelectorArgs {
                device_id: Some(_),
                url: None
            })
        ));

        let by_url = Cli::try_parse_from(["isolapurr", "status", "--url", "http://192.168.31.224"])
            .expect("status by url should parse");
        assert!(matches!(
            by_url.command,
            Command::Status(ApiSelectorArgs {
                device_id: None,
                url: Some(_)
            })
        ));

        let err = Cli::try_parse_from(["isolapurr", "status", "--hardware", "abc"])
            .expect_err("legacy status --hardware must fail");
        assert!(err.to_string().contains("unexpected argument"));

        let err = Cli::try_parse_from(["isolapurr", "status", "--device", "abc"])
            .expect_err("legacy status --device must fail");
        assert!(err.to_string().contains("unexpected argument"));
    }

    #[test]
    fn settings_name_cli_parses_canonical_device_id_selector() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "settings",
            "name",
            "set",
            "--device-id",
            "aabbccddeeff",
            "--name",
            "Studio 猫",
        ])
        .expect("settings name set should parse");
        assert!(matches!(
            cli.command,
            Command::Settings {
                command: SettingsCommand::Name {
                    command: SettingsNameCommand::Set { selector, name }
                }
            } if selector.device_id.as_deref() == Some("aabbccddeeff") && name == "Studio 猫"
        ));
    }

    #[test]
    fn identify_cli_parses_current_api_selectors() {
        let by_id = Cli::try_parse_from(["isolapurr", "identify", "--device-id", "aabbccddeeff"])
            .expect("identify by device-id should parse");
        assert!(matches!(
            by_id.command,
            Command::Identify(ApiSelectorArgs {
                device_id: Some(_),
                url: None
            })
        ));

        let by_url =
            Cli::try_parse_from(["isolapurr", "identify", "--url", "http://192.168.31.224"])
                .expect("identify by url should parse");
        assert!(matches!(
            by_url.command,
            Command::Identify(ApiSelectorArgs {
                device_id: None,
                url: Some(_)
            })
        ));

        let err = Cli::try_parse_from([
            "isolapurr",
            "identify",
            "--device-id",
            "aabbccddeeff",
            "--url",
            "http://192.168.31.224",
        ])
        .expect_err("conflicting selectors must fail");
        assert!(err.to_string().contains("cannot be used with"));
    }

    #[test]
    fn hardware_save_uses_current_selector_shape() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "hardware",
            "save",
            "--device-id",
            "aabbccddeeff",
            "--name",
            "Bench Hub",
            "--port-path",
            "/dev/cu.usbmodem101",
        ])
        .expect("hardware save should parse");

        let Command::Hardware {
            command:
                HardwareCommand::Save {
                    device_id,
                    name,
                    port_path,
                    url,
                    web_serial_label,
                },
        } = cli.command
        else {
            panic!("expected hardware save command");
        };
        assert_eq!(device_id, "aabbccddeeff");
        assert_eq!(name, "Bench Hub");
        assert_eq!(port_path.as_deref(), Some("/dev/cu.usbmodem101"));
        assert!(url.is_none());
        assert!(web_serial_label.is_none());

        let err = Cli::try_parse_from([
            "isolapurr",
            "hardware",
            "save",
            "--id",
            "legacy",
            "--name",
            "Bench Hub",
        ])
        .expect_err("legacy hardware save --id must fail");
        assert!(err.to_string().contains("unexpected argument"));

        let err = Cli::try_parse_from([
            "isolapurr",
            "hardware",
            "save",
            "--device-id",
            "aabbccddeeff",
            "--name",
            "Bench Hub",
            "--transport",
            "local-usb",
        ])
        .expect_err("legacy hardware save --transport must fail");
        assert!(err.to_string().contains("unexpected argument"));
    }

    #[test]
    fn settings_reset_cli_parses_scope_and_confirmation_flag() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "--json",
            "settings",
            "reset",
            "--device-id",
            "aabbcc001122",
            "other",
            "--yes",
        ])
        .expect("settings reset should parse");
        let Command::Settings {
            command:
                SettingsCommand::Reset {
                    selector,
                    scope,
                    yes,
                },
        } = cli.command
        else {
            panic!("expected settings reset command");
        };
        assert_eq!(selector.device_id.as_deref(), Some("aabbcc001122"));
        assert!(matches!(scope, SettingsResetScopeArg::Other));
        assert!(yes);
        assert!(cli.json);
    }

    #[test]
    fn power_show_rejects_temporary_device_selector_forms() {
        let err = Cli::try_parse_from(["isolapurr", "power", "show", "--device", "temporary"])
            .expect_err("legacy power selector must fail");
        assert!(err.to_string().contains("unexpected argument"));
    }

    #[test]
    fn settings_reset_json_mode_parses_without_confirmation_flag() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "--json",
            "settings",
            "reset",
            "--device-id",
            "aabbcc001122",
            "wifi",
        ])
        .expect("json settings reset should parse without --yes");
        let Command::Settings {
            command:
                SettingsCommand::Reset {
                    selector,
                    scope,
                    yes,
                },
        } = cli.command
        else {
            panic!("expected settings reset command");
        };
        assert_eq!(selector.device_id.as_deref(), Some("aabbcc001122"));
        assert!(matches!(scope, SettingsResetScopeArg::Wifi));
        assert!(!yes);
        assert!(cli.json);
    }

    #[test]
    fn idle_bias_cli_parses_set_and_confirmation_flag() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "power",
            "idle-bias",
            "set",
            "--device-id",
            "aabbccddeeff",
            "--enabled",
            "true",
            "--yes",
        ])
        .expect("idle-bias set should parse");

        let Command::Power {
            command:
                PowerCommand::IdleBias {
                    command:
                        IdleBiasCommand::Set {
                            selector,
                            enabled,
                            yes,
                        },
                },
        } = cli.command
        else {
            panic!("expected idle-bias set command");
        };
        assert_eq!(selector.device_id.as_deref(), Some("aabbccddeeff"));
        assert!(enabled);
        assert!(yes);
    }

    #[test]
    fn idle_bias_cli_requires_explicit_enabled_value() {
        let err = Cli::try_parse_from([
            "isolapurr",
            "power",
            "idle-bias",
            "set",
            "--device-id",
            "aabbccddeeff",
            "--yes",
        ])
        .expect_err("idle-bias set should require --enabled");

        assert!(err.to_string().contains("--enabled"));
    }

    #[test]
    fn idle_bias_timeout_budget_scales_with_full_sweep_points() {
        assert_eq!(
            idle_bias_total_timeout(37),
            Duration::from_secs(37 * 4 + 30)
        );
        assert_eq!(idle_bias_total_timeout(0), Duration::from_secs(34));
    }

    #[test]
    fn idle_bias_cli_parses_run_without_confirmation_in_json_mode() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "--json",
            "power",
            "idle-bias",
            "run",
            "--device-id",
            "aabbccddeeff",
            "--yes",
        ])
        .expect("idle-bias run should parse");

        let Command::Power {
            command:
                PowerCommand::IdleBias {
                    command: IdleBiasCommand::Run { selector, yes },
                },
        } = cli.command
        else {
            panic!("expected idle-bias run command");
        };
        assert_eq!(selector.device_id.as_deref(), Some("aabbccddeeff"));
        assert!(yes);
        assert!(cli.json);
    }

    #[test]
    fn idle_bias_finalize_snapshot_rejects_failed_runs() {
        let snapshot = CliIdleBias {
            run: CliIdleBiasRun {
                state: "failed".to_string(),
                completed_points: 12,
                point_count: 37,
                target_voltage_mv: Some(9000),
                error: Some(CliIdleBiasError {
                    code: "attach_detected".to_string(),
                    message: "disconnect USB-C load before calibration".to_string(),
                }),
            },
            ..CliIdleBias::default()
        };

        let err = finalize_idle_bias_snapshot(&snapshot)
            .expect_err("failed calibration should surface as an error");
        assert!(err.to_string().contains("idle-bias calibration failed"));
        assert!(err.to_string().contains("attach_detected"));
        assert!(
            err.to_string()
                .contains("disconnect USB-C load before calibration")
        );
    }

    #[test]
    fn idle_bias_finalize_snapshot_keeps_completed_runs() {
        let snapshot = CliIdleBias {
            correction_enabled: true,
            run: CliIdleBiasRun {
                state: "completed".to_string(),
                completed_points: 37,
                point_count: 37,
                target_voltage_mv: None,
                error: None,
            },
            ..CliIdleBias::default()
        };

        let done =
            finalize_idle_bias_snapshot(&snapshot).expect("completed calibration should succeed");
        assert!(done);
        assert_eq!(snapshot.run.state, "completed");
        assert!(snapshot.correction_enabled);
    }

    #[test]
    fn ports_power_accepts_explicit_boolean_value() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "ports",
            "--device-id",
            "aabbcc001122",
            "power",
            "--port",
            "port_a",
            "--enabled",
            "false",
        ])
        .expect("explicit boolean value should parse");

        let Command::Ports {
            command: Some(PortsCommand::Power { enabled, .. }),
            ..
        } = cli.command
        else {
            panic!("expected ports power command");
        };
        assert!(!enabled);
    }

    #[test]
    fn ports_data_accepts_explicit_boolean_value() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "ports",
            "--device-id",
            "aabbcc001122",
            "data",
            "--port",
            "port_c",
            "--connected",
            "true",
        ])
        .expect("explicit data boolean value should parse");

        let Command::Ports {
            command: Some(PortsCommand::Data { connected, .. }),
            ..
        } = cli.command
        else {
            panic!("expected ports data command");
        };
        assert!(connected);
    }

    #[test]
    fn flash_accepts_non_project_confirmation_flag() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "flash",
            "--device-id",
            "aabbcc001122",
            "--catalog",
            "catalog.json",
            "--artifact",
            "app",
            "--real",
            "--first-time",
            "--confirm-non-project-firmware",
        ])
        .expect("confirmation flag should parse");

        let Command::Flash(args) = cli.command else {
            panic!("expected flash command");
        };
        assert!(args.confirm_non_project_firmware);
    }

    #[test]
    fn source_capability_accepts_protocol_and_pd_voltage_flags() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "power",
            "source-capability",
            "set",
            "--device-id",
            "f293cc9c139e",
            "--power-watts",
            "65",
            "--pd",
            "true",
            "--pps",
            "true",
            "--qc20",
            "false",
            "--qc30",
            "true",
            "--fcp",
            "true",
            "--afc",
            "false",
            "--scp",
            "true",
            "--pe20",
            "false",
            "--bc12",
            "true",
            "--sfcp",
            "false",
            "--fixed-pd-voltages",
            "9000,15000,20000",
            "--pps3-limit-ma",
            "5000",
            "--pd-pps-5a",
            "false",
            "--type-c-broadcast-ma",
            "1500",
            "--scp-limit-ma",
            "5000",
            "--fcp-afc-sfcp-limit-ma",
            "3250",
        ])
        .expect("source capability command should parse");

        let Command::Power {
            command:
                PowerCommand::SourceCapability {
                    command:
                        SourceCapabilityCommand::Set {
                            args:
                                SourceCapabilitySetArgs {
                                    power_watts,
                                    pd,
                                    pps,
                                    qc20,
                                    qc30,
                                    fcp,
                                    afc,
                                    scp,
                                    pe20,
                                    bc12,
                                    sfcp,
                                    fixed_pd_voltages,
                                    pps3_limit_ma,
                                    pd_pps_5a,
                                    type_c_broadcast_ma,
                                    scp_limit_ma,
                                    fcp_afc_sfcp_limit_ma,
                                    qc20_20v_enabled,
                                    qc30_20v_enabled,
                                    pe20_20v_enabled,
                                    non_pd_12v_enabled,
                                },
                            ..
                        },
                },
        } = cli.command
        else {
            panic!("expected power source-capability set command");
        };

        assert_eq!(power_watts, Some(65));
        assert_eq!(pd, Some(true));
        assert_eq!(pps, Some(true));
        assert_eq!(qc20, Some(false));
        assert_eq!(qc30, Some(true));
        assert_eq!(fcp, Some(true));
        assert_eq!(afc, Some(false));
        assert_eq!(scp, Some(true));
        assert_eq!(pe20, Some(false));
        assert_eq!(bc12, Some(true));
        assert_eq!(sfcp, Some(false));
        assert_eq!(fixed_pd_voltages.as_deref(), Some("9000,15000,20000"));
        assert_eq!(pps3_limit_ma, Some(5000));
        assert_eq!(pd_pps_5a, Some(false));
        assert_eq!(type_c_broadcast_ma, Some(1500));
        assert_eq!(scp_limit_ma, Some(5000));
        assert_eq!(fcp_afc_sfcp_limit_ma, Some(3250));
        assert_eq!(qc20_20v_enabled, None);
        assert_eq!(qc30_20v_enabled, None);
        assert_eq!(pe20_20v_enabled, None);
        assert_eq!(non_pd_12v_enabled, None);
    }

    #[test]
    fn power_output_manual_accepts_owner_facing_flags() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "power",
            "output",
            "manual",
            "--device-id",
            "f293cc9c139e",
            "--voltage-mv",
            "9000",
            "--current-limit-ma",
            "3000",
            "--usb-c-path",
            "forced-on",
        ])
        .expect("power output manual command should parse");

        let Command::Power {
            command:
                PowerCommand::Output {
                    command:
                        OutputCommand::Manual {
                            args:
                                ManualOutputArgs {
                                    voltage_mv,
                                    current_limit_ma,
                                    tps_cdc_rise_mv,
                                    cable_resistance_mohm,
                                    usb_c_path,
                                },
                            ..
                        },
                },
        } = cli.command
        else {
            panic!("expected power output manual command");
        };

        assert_eq!(voltage_mv, Some(9000));
        assert_eq!(current_limit_ma, Some(3000));
        assert_eq!(tps_cdc_rise_mv, None);
        assert_eq!(cable_resistance_mohm, None);
        assert!(matches!(usb_c_path, Some(OutputUsbCPathArg::ForcedOn)));
    }

    #[test]
    fn power_output_manual_accepts_cable_loop_resistance() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "power",
            "output",
            "manual",
            "--device-id",
            "f293cc9c139e",
            "--cable-resistance-mohm",
            "100",
        ])
        .expect("cable resistance should parse");

        let Command::Power {
            command:
                PowerCommand::Output {
                    command:
                        OutputCommand::Manual {
                            args:
                                ManualOutputArgs {
                                    cable_resistance_mohm,
                                    tps_cdc_rise_mv,
                                    ..
                                },
                            ..
                        },
                },
        } = cli.command
        else {
            panic!("expected power output manual command");
        };

        assert_eq!(cable_resistance_mohm, Some(100));
        assert_eq!(tps_cdc_rise_mv, None);
    }

    #[test]
    fn power_output_manual_rejects_both_cable_compensation_flags() {
        let err = Cli::try_parse_from([
            "isolapurr",
            "power",
            "output",
            "manual",
            "--device-id",
            "f293cc9c139e",
            "--cable-resistance-mohm",
            "100",
            "--tps-cdc-rise-mv",
            "500",
        ])
        .expect_err("legacy and cable-resistance flags must be mutually exclusive");

        assert!(err.to_string().contains("cannot be used with"));
    }

    #[test]
    fn power_output_auto_parses_without_manual_flags() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "power",
            "output",
            "auto",
            "--device-id",
            "f293cc9c139e",
        ])
        .expect("power output auto command should parse");

        let Command::Power {
            command:
                PowerCommand::Output {
                    command: OutputCommand::Auto { .. },
                },
        } = cli.command
        else {
            panic!("expected power output auto command");
        };
    }

    #[test]
    fn power_runtime_output_parses() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "power",
            "runtime",
            "output",
            "--device-id",
            "f293cc9c139e",
            "--enabled",
            "false",
        ])
        .expect("power runtime output command should parse");

        let Command::Power {
            command:
                PowerCommand::Runtime {
                    command: RuntimeCommand::Output { enabled, .. },
                },
        } = cli.command
        else {
            panic!("expected power runtime output command");
        };

        assert!(!enabled);
    }

    #[test]
    fn power_runtime_discharge_parses() {
        let cli = Cli::try_parse_from([
            "isolapurr",
            "power",
            "runtime",
            "discharge",
            "--device-id",
            "f293cc9c139e",
            "--enabled",
            "true",
        ])
        .expect("power runtime discharge command should parse");

        let Command::Power {
            command:
                PowerCommand::Runtime {
                    command: RuntimeCommand::Discharge { enabled, .. },
                },
        } = cli.command
        else {
            panic!("expected power runtime discharge command");
        };

        assert!(enabled);
    }

    #[test]
    fn power_commands_reject_temporary_device_selector() {
        let err = Cli::try_parse_from([
            "isolapurr",
            "power",
            "show",
            "--port-path",
            "usb--dev-cu-usbmodem21221401",
        ])
        .expect_err("power show should reject Local USB port selector");

        assert!(
            err.to_string()
                .contains("unexpected argument '--port-path'")
        );
    }
}

#[cfg(test)]
mod tests_cli;
