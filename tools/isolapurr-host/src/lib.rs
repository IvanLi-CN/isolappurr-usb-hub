use anyhow::{Context as _, anyhow};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use directories::ProjectDirs;
use rand::{Rng as _, distributions::Alphanumeric};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    net::SocketAddr,
    path::{Path as FsPath, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpListener,
    sync::{Mutex, OwnedMutexGuard},
};
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    services::{ServeDir, ServeFile},
};

pub const DEFAULT_BIND: &str = "127.0.0.1:51200";
pub const DEFAULT_IPC_FILE_NAME: &str = "devd.sock";
pub const DEFAULT_WINDOWS_PIPE_NAME: &str = r"\\.\pipe\isolapurr-devd";
const STORAGE_FILE_NAME: &str = "devices.json";
const STORAGE_SETTINGS_FILE_NAME: &str = "settings.json";
const STORAGE_SCHEMA_VERSION: u8 = 1;
const DEFAULT_FLASH_ADDRESS: u64 = 0x10000;
const LEASE_TTL_MS: u64 = 8_000;
const LEASE_HEARTBEAT_INTERVAL_MS: u64 = 2_000;
const SERIAL_BAUD: u32 = 115_200;
const SERIAL_TIMEOUT_MS: u64 = 1_500;
const SERIAL_READ_TIMEOUT_MS: u64 = 400;
const SERIAL_READ_RETRY_DELAY_MS: u64 = 100;
const SERIAL_POWER_CONFIG_EARLY_VERIFY_TIMEOUT_MS: u64 = 1_500;
const SERIAL_SETTINGS_RESET_TIMEOUT_MS: u64 = 5_000;
const MAX_SESSION_ITEMS: usize = 500;
pub const DEFAULT_IPC_IDLE_TIMEOUT_SECS: u64 = 30;
const PROJECT_FIRMWARE_NAME: &str = "isolapurr-usb-hub";
const MIN_COMPATIBLE_FIRMWARE_VERSION: &str = "0.1.0";

pub fn release_version() -> &'static str {
    option_env!("ISOLAPURR_RELEASE_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

pub fn normalize_device_display_name(value: &str) -> anyhow::Result<String> {
    let trimmed = value.trim();
    let bytes = trimmed.as_bytes();
    if bytes.is_empty() || bytes.len() > 48 {
        return Err(anyhow!("device name must be 1-48 UTF-8 bytes"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(anyhow!("device name must not contain control characters"));
    }
    Ok(trimmed.to_string())
}

#[derive(Debug, Clone)]
pub struct DevdConfig {
    pub bind: SocketAddr,
    pub web_root: Option<PathBuf>,
    pub allow_dev_cors: bool,
}

impl DevdConfig {
    pub fn new(bind: SocketAddr, web_root: Option<PathBuf>, allow_dev_cors: bool) -> Self {
        Self {
            bind,
            web_root,
            allow_dev_cors,
        }
    }
}

#[derive(Debug, Clone)]
pub struct IpcConfig {
    pub endpoint: String,
    pub idle_timeout: Option<Duration>,
}

impl IpcConfig {
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
            idle_timeout: Some(Duration::from_secs(DEFAULT_IPC_IDLE_TIMEOUT_SECS)),
        }
    }

    pub fn with_idle_timeout(mut self, idle_timeout: Option<Duration>) -> Self {
        self.idle_timeout = idle_timeout;
        self
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IpcRequest {
    pub id: String,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct IpcResponse {
    pub id: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn default_ipc_endpoint() -> String {
    #[cfg(windows)]
    {
        DEFAULT_WINDOWS_PIPE_NAME.to_string()
    }
    #[cfg(not(windows))]
    {
        let base = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join(format!("isolapurr-{}", user_id_hint())));
        base.join("isolapurr")
            .join(DEFAULT_IPC_FILE_NAME)
            .to_string_lossy()
            .to_string()
    }
}

#[cfg(not(windows))]
fn user_id_hint() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "user".to_string())
}

#[derive(Clone)]
struct AppState {
    token: String,
    base_url: String,
    inner: Arc<Mutex<DevdState>>,
}

impl AppState {
    fn new(base_url: impl Into<String>) -> Self {
        Self {
            token: generate_token(),
            base_url: base_url.into(),
            inner: Arc::new(Mutex::new(DevdState::default())),
        }
    }
}

#[derive(Clone)]
struct IpcRuntime {
    app: AppState,
    lifecycle: Arc<Mutex<IpcLifecycle>>,
}

impl IpcRuntime {
    fn new(app: AppState) -> Self {
        Self {
            app,
            lifecycle: Arc::new(Mutex::new(IpcLifecycle::default())),
        }
    }
}

struct IpcLifecycle {
    active_clients: usize,
    last_activity: Instant,
}

impl Default for IpcLifecycle {
    fn default() -> Self {
        Self {
            active_clients: 0,
            last_activity: Instant::now(),
        }
    }
}

#[derive(Default)]
struct DevdState {
    devices: HashMap<String, DeviceRecord>,
    leases: HashMap<String, LeaseRecord>,
    exclusive_ports: HashMap<String, String>,
    serial_port_locks: HashMap<String, Arc<Mutex<()>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRecord {
    pub id: String,
    pub display_name: String,
    pub connection: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usb: Option<UsbTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http: Option<HttpTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub identity: Option<Value>,
    #[serde(default)]
    pub session: DeviceSession,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbTarget {
    pub port_path: String,
    pub label: String,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub serial_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HttpTarget {
    pub base_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeviceSession {
    #[serde(default)]
    pub logs: VecDeque<SessionItem>,
    #[serde(default)]
    pub traces: VecDeque<SessionItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionItem {
    pub id: String,
    pub timestamp_unix_ms: u128,
    pub level: String,
    pub message: String,
    pub payload: Value,
}

#[derive(Debug, Clone)]
struct LeaseRecord {
    lease_id: String,
    device_id: String,
    port_path: Option<String>,
    expires_at: Instant,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapResponse {
    token: String,
    agent_base_url: String,
    app: BootstrapApp,
}

#[derive(Debug, Serialize)]
struct BootstrapApp {
    name: &'static str,
    version: &'static str,
    mode: &'static str,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct StorageSettings {
    theme: String,
}

include!("lib/device_profile.rs");

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FirmwareCatalog {
    #[serde(rename = "schemaVersion", alias = "schema_version")]
    pub schema_version: String,
    #[serde(default)]
    pub artifacts: Vec<FirmwareArtifact>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareArtifact {
    pub artifact_id: String,
    pub target: String,
    pub version: String,
    #[serde(default)]
    pub git_sha: Option<String>,
    #[serde(default)]
    pub build_id: Option<String>,
    #[serde(default)]
    pub files: Vec<FirmwareFile>,
    #[serde(default)]
    pub compiled_profile: Option<String>,
    #[serde(default)]
    pub compatible_hardware: Option<CompatibleHardware>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareFile {
    pub kind: String,
    pub path: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub flash_address: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct LeaseRequest {
    device_id: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct LeaseResponse {
    lease_id: String,
    device_id: String,
    heartbeat_interval_ms: u64,
    lease_ttl_ms: u64,
}

#[derive(Debug, Deserialize)]
struct DeviceQuery {
    lease_id: Option<String>,
    tail: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct PowerOwnerQuery {
    owner: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WifiRequest {
    ssid: String,
    psk: String,
}

#[derive(Debug, Deserialize)]
struct HubRouteRequest {
    route: String,
}

#[derive(Debug, Deserialize)]
struct FlashRequest {
    catalog_path: PathBuf,
    artifact_id: String,
    #[serde(default)]
    real: bool,
    #[serde(default)]
    first_time: bool,
    #[serde(default)]
    confirm_non_project_firmware: bool,
    #[serde(default)]
    expected_identity: Option<DeviceIdentity>,
    lease_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FirmwareUploadFlashRequest {
    address: u64,
    file_name: String,
    file_base64: String,
    expected_identity: DeviceIdentity,
    #[serde(default)]
    compiled_profile: Option<String>,
    #[serde(default)]
    compatible_hardware: Option<CompatibleHardware>,
    lease_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BundledFirmwareFlashRequest {
    catalog: FirmwareCatalog,
    artifact_id: String,
    file_kind: String,
    file_name: String,
    file_base64: String,
    #[serde(default)]
    first_time: bool,
    #[serde(default)]
    confirm_non_project_firmware: bool,
    #[serde(default)]
    expected_identity: Option<DeviceIdentity>,
    lease_id: String,
}

#[derive(Debug, Deserialize)]
struct StorageImportRequest {
    #[serde(default)]
    devices: Vec<Value>,
    #[serde(default)]
    profiles: Vec<DeviceProfile>,
    #[serde(default)]
    settings: Option<StorageSettings>,
}

#[derive(Debug, Deserialize)]
struct StorageSettingsRequest {
    settings: StorageSettings,
}

#[derive(Debug, Serialize)]
struct ErrorEnvelope {
    error: ErrorInfo,
}

#[derive(Debug, Serialize)]
struct ErrorInfo {
    code: &'static str,
    message: String,
    retryable: bool,
}

include!("lib/ipc.rs");
#[path = "lib/board_info.rs"]
mod board_info;
include!("lib/http_bridge.rs");

#[path = "lib/topology_probe.rs"]
mod topology_probe;
include!("lib/device_io.rs");
include!("lib/storage_catalog.rs");

#[cfg(test)]
mod tests {
    include!("lib/tests.rs");
}
