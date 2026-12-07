import type {
  DeviceApiError,
  DeviceInfoResponse,
  DeviceNameMutationResponse,
  IdentifyResponse,
  IdleBiasResponse,
  PdDiagnosticsResponse,
  PowerConfigInput,
  PowerConfigResponse,
  RebootResponse,
  Result,
  SettingsResetResponse,
  SettingsResetScope,
  WifiConfigInput,
  WifiConfigResponse,
  WifiMutationResponse,
} from "../domain/deviceApi";
import type { StoredDevice } from "../domain/devices";
import type {
  HubState,
  Port,
  PortId,
  UsbCDownstreamRoute,
} from "../domain/ports";
import type { CrossTabRuntimeLeaseState } from "./cross-tab-runtime";

export type ConnectionState = "online" | "offline" | "unknown";
export type DeviceTransport = "http" | "web_serial" | "local_usb";
export type ActiveConnectionEndpoint =
  | { kind: "http"; url: string }
  | { kind: "local_usb"; portPath: string }
  | {
      kind: "web_serial";
      usbVendorId?: number;
      usbProductId?: number;
    };

export type RuntimeIdentityBinding = {
  transport: DeviceTransport;
  binding: object | string;
  endpoint: ActiveConnectionEndpoint;
};

export type ConnectionPresentation = {
  connectionLabel: string;
  endpointLabel: string;
};

export function resolvePolledActiveEndpoint({
  currentGeneration,
  identityVerified,
  transportLocked,
  portsBinding,
  infoBinding,
  portsEndpoint,
  infoEndpoint,
}: {
  currentGeneration: boolean;
  identityVerified: boolean;
  transportLocked: boolean;
  portsBinding: object | string | null;
  infoBinding: object | string | null;
  portsEndpoint: ActiveConnectionEndpoint | null;
  infoEndpoint: ActiveConnectionEndpoint | null;
}): ActiveConnectionEndpoint | null {
  if (
    !currentGeneration ||
    !identityVerified ||
    transportLocked ||
    portsBinding === null ||
    portsBinding !== infoBinding ||
    JSON.stringify(portsEndpoint) !== JSON.stringify(infoEndpoint)
  ) {
    return null;
  }
  return infoEndpoint;
}

export const RUNTIME_MUTATION_METHODS = new Set([
  "identify",
  "wifi.set",
  "wifi.clear",
  "settings.name.set",
  "settings.name.clear",
  "settings.reset",
  "reboot",
  "power.config_set",
  "power.config_defaults",
  "power.lock",
  "power.runtime_set",
  "power.idle_bias_set",
  "power.idle_bias_run",
  "power.idle_bias_clear",
  "port.power_set",
  "port.data_set",
  "port.replug",
  "hub.route_set",
]);

export function takeoverRecoveryError(message: string): DeviceApiError {
  return {
    kind: "busy",
    message,
    retryable: true,
    recovery: "takeover",
  };
}

export function staleRuntimeMutationError(): DeviceApiError {
  return takeoverRecoveryError(
    "This browser tab lost device control. Take over and retry.",
  );
}

export function runtimeMutationDispatchError(
  method: string,
  hasCurrentLease: boolean,
): DeviceApiError | null {
  if (!RUNTIME_MUTATION_METHODS.has(method) || hasCurrentLease) {
    return null;
  }
  return takeoverRecoveryError(
    "This browser tab no longer controls the device. Take over control and retry.",
  );
}

export function runtimeMutationIdentityError(
  method: string,
  identityVerified: boolean,
): DeviceApiError | null {
  if (!RUNTIME_MUTATION_METHODS.has(method) || identityVerified) {
    return null;
  }
  return {
    kind: "invalid_response",
    message: "device identity is not confirmed",
  };
}

export function isRuntimeIdentityVerifiedForTransport(
  runtime:
    | Pick<DeviceRuntime, "identityVerified" | "transport" | "activeEndpoint">
    | null
    | undefined,
  transport: DeviceTransport,
): boolean {
  return (
    runtime?.identityVerified === true &&
    runtime.transport === transport &&
    runtime.activeEndpoint?.kind === transport
  );
}

export function isRuntimeIdentityVerifiedForBinding(
  runtime:
    | Pick<DeviceRuntime, "identityVerified" | "transport" | "activeEndpoint">
    | null
    | undefined,
  transport: DeviceTransport,
  confirmedBinding: RuntimeIdentityBinding | null | undefined,
  dispatchBinding: object | string | null | undefined,
): boolean {
  return (
    isRuntimeIdentityVerifiedForTransport(runtime, transport) &&
    confirmedBinding?.transport === transport &&
    confirmedBinding.binding === dispatchBinding &&
    sameActiveEndpoint(runtime?.activeEndpoint, confirmedBinding.endpoint)
  );
}

function sameActiveEndpoint(
  left: ActiveConnectionEndpoint | null | undefined,
  right: ActiveConnectionEndpoint | null | undefined,
): boolean {
  if (!left || !right || left.kind !== right.kind) {
    return false;
  }
  if (left.kind === "http" && right.kind === "http") {
    return left.url === right.url;
  }
  if (left.kind === "local_usb" && right.kind === "local_usb") {
    return left.portPath === right.portPath;
  }
  return (
    left.kind === "web_serial" &&
    right.kind === "web_serial" &&
    left.usbVendorId === right.usbVendorId &&
    left.usbProductId === right.usbProductId
  );
}

export function crossTabRuntimeTimeoutResult<T>(method: string): Result<T> {
  return {
    ok: false,
    error: takeoverRecoveryError(
      `The active browser tab did not confirm ${method}. Take over control and retry.`,
    ),
  };
}

export function fenceRuntimeMutationResult<T>(
  result: Result<T>,
  hasCurrentLease: boolean,
): Result<T> {
  if (hasCurrentLease) {
    return result;
  }
  return {
    ok: false,
    error: takeoverRecoveryError(
      "This browser tab lost control while the device request was running. Take over control and retry.",
    ),
  };
}

export type ChannelRuntime = {
  lastOkAt: number | null;
  lastError: DeviceApiError | null;
};

export type SharedRuntimeCommandKind = "query" | "mutation";
export type SharedRuntimeCommandStatus =
  | "queued"
  | "running"
  | "done"
  | "failed";

export type SharedRuntimeCommandState = {
  requestId: string;
  deviceId: string;
  sourceTabId: string;
  kind: SharedRuntimeCommandKind;
  method: string;
  state: SharedRuntimeCommandStatus;
  queuedAt: string;
  startedAt: string | null;
  finishedAt: string | null;
  revision: number;
  errorMessage: string | null;
};

export type DeviceRuntime = {
  lastOkAt: number | null;
  lastError: DeviceApiError | null;
  transport: DeviceTransport | null;
  activeEndpoint: ActiveConnectionEndpoint | null;
  identityVerified: boolean;
  channels: Record<DeviceTransport, ChannelRuntime>;
  hub: HubState | null;
  deviceInfo?: DeviceInfoResponse;
  ports: Record<PortId, Port> | null;
  pending: Record<PortId, boolean>;
  powerConfig: PowerConfigResponse | null;
  idleBias: IdleBiasResponse | null;
  pdDiagnostics: PdDiagnosticsResponse | null;
  revision: number;
  command: SharedRuntimeCommandState | null;
};

export function isDevicePollCurrent(
  isLeader: boolean,
  generation: number,
  currentGeneration: number,
): boolean {
  return isLeader && generation === currentGeneration;
}

export function takePendingDevicePollBaseUrl(
  pendingByDevice: Record<string, string | undefined>,
  deviceId: string,
  retryBaseUrl: string | null,
): string | null {
  const pendingBaseUrl = pendingByDevice[deviceId] ?? null;
  delete pendingByDevice[deviceId];
  return pendingBaseUrl ?? retryBaseUrl;
}

export function resetDeviceRuntimeConnectionState(
  runtimeById: Record<string, DeviceRuntime>,
): Record<string, DeviceRuntime> {
  let changed = false;
  const next: Record<string, DeviceRuntime> = {};
  for (const [deviceId, runtime] of Object.entries(runtimeById)) {
    const channels = Object.fromEntries(
      Object.entries(runtime.channels).map(([transport]) => [
        transport,
        { lastOkAt: null, lastError: null },
      ]),
    ) as Record<DeviceTransport, ChannelRuntime>;
    if (
      runtime.lastOkAt !== null ||
      runtime.transport !== null ||
      runtime.activeEndpoint !== null ||
      runtime.identityVerified ||
      Object.values(runtime.channels).some(
        (channel) => channel.lastOkAt !== null || channel.lastError !== null,
      )
    ) {
      changed = true;
    }
    next[deviceId] = {
      ...runtime,
      lastOkAt: null,
      lastError: null,
      transport: null,
      activeEndpoint: null,
      identityVerified: false,
      channels,
    };
  }
  return changed ? next : runtimeById;
}

export function applyOptimisticPowerConfig(
  current: PowerConfigResponse | null | undefined,
  input: PowerConfigInput,
): PowerConfigResponse | null {
  if (!current) {
    return null;
  }
  return {
    ...current,
    hardware: input.hardware,
    persisted: true,
    tps_mode: input.tps_mode,
    light_load_mode: input.light_load_mode,
    sw2303_line_compensation: input.sw2303_line_compensation,
    capability: {
      ...input.capability,
      protocols: { ...input.capability.protocols },
      pd: {
        ...input.capability.pd,
        fixed_voltages_mv: [...input.capability.pd.fixed_voltages_mv],
      },
      current: { ...input.capability.current },
      fast_charge: { ...input.capability.fast_charge },
    },
    manual: {
      ...current.manual,
      ...input.manual,
    },
  };
}

export type DeviceRuntimeContextValue = {
  now: number;
  runtimeById: Record<string, DeviceRuntime>;
  coordination: CrossTabRuntimeLeaseState;
  canControlHardware: boolean;
  connectionState: (deviceId: string) => ConnectionState;
  lastOkAt: (deviceId: string) => number | null;
  lastErrorLabel: (deviceId: string) => string | null;
  transport: (deviceId: string) => DeviceTransport | null;
  connectionPresentation: (deviceId: string) => ConnectionPresentation;
  wifiManagementTransport: (deviceId: string) => DeviceTransport | null;
  channelState: (
    deviceId: string,
    transport: DeviceTransport,
  ) => ConnectionState;
  hub: (deviceId: string) => HubState | null;
  port: (deviceId: string, portId: PortId) => Port | null;
  pending: (deviceId: string, portId: PortId) => boolean;
  displayName: (deviceId: string) => string;
  displayNameInfo: (deviceId: string) => DeviceInfoResponse | null;
  powerLockOwner: (deviceId: string) => number;
  requestControlTakeover: () => Promise<CrossTabRuntimeLeaseState>;
  refreshDevice: (deviceId: string) => Promise<void>;
  deviceInfo: (deviceId: string) => Promise<Result<DeviceInfoResponse>>;
  identify: (deviceId: string) => Promise<Result<IdentifyResponse>>;
  wifiConfig: (deviceId: string) => Promise<Result<WifiConfigResponse>>;
  saveWifiConfig: (
    deviceId: string,
    input: WifiConfigInput,
  ) => Promise<Result<WifiMutationResponse>>;
  clearWifiConfig: (deviceId: string) => Promise<Result<WifiMutationResponse>>;
  resetSettings: (
    deviceId: string,
    scope: SettingsResetScope,
  ) => Promise<Result<SettingsResetResponse>>;
  rebootDevice: (deviceId: string) => Promise<Result<RebootResponse>>;
  pdDiagnostics: (deviceId: string) => Promise<Result<PdDiagnosticsResponse>>;
  powerConfig: (deviceId: string) => Promise<Result<PowerConfigResponse>>;
  idleBias: (deviceId: string) => Promise<Result<IdleBiasResponse>>;
  savePowerConfig: (
    deviceId: string,
    input: PowerConfigInput,
    owner: number,
  ) => Promise<Result<PowerConfigResponse>>;
  restorePowerDefaults: (
    deviceId: string,
    owner: number,
  ) => Promise<Result<PowerConfigResponse>>;
  setPowerLock: (
    deviceId: string,
    owner: number,
    acquire: boolean,
  ) => Promise<Result<PowerConfigResponse>>;
  setPowerRuntime: (
    deviceId: string,
    owner: number,
    action: "output" | "discharge",
    enabled: boolean,
  ) => Promise<Result<PowerConfigResponse>>;
  setIdleBiasCorrection: (
    deviceId: string,
    correctionEnabled: boolean,
    owner: number,
  ) => Promise<Result<IdleBiasResponse>>;
  runIdleBiasCalibration: (
    deviceId: string,
    owner: number,
  ) => Promise<Result<IdleBiasResponse>>;
  clearIdleBiasCalibration: (
    deviceId: string,
    owner: number,
  ) => Promise<Result<IdleBiasResponse>>;
  setPower: (
    deviceId: string,
    portId: PortId,
    enabled: boolean,
  ) => Promise<Result<{ accepted: true }>>;
  setData: (
    deviceId: string,
    portId: PortId,
    connected: boolean,
  ) => Promise<Result<{ accepted: true }>>;
  replug: (deviceId: string, portId: PortId) => Promise<void>;
  setUsbCDownstreamRoute: (
    deviceId: string,
    route: UsbCDownstreamRoute,
  ) => Promise<void>;
  setDeviceName: (
    deviceId: string,
    name: string,
  ) => Promise<Result<DeviceNameMutationResponse>>;
  clearDeviceName: (
    deviceId: string,
  ) => Promise<Result<DeviceNameMutationResponse>>;
};

export function httpBaseUrlForDevice(device: StoredDevice): string {
  return device.transports?.httpBaseUrl ?? device.baseUrl;
}

export function httpRequestBaseUrlForDevice(
  device: StoredDevice,
  runtime:
    | Pick<DeviceRuntime, "transport" | "activeEndpoint" | "identityVerified">
    | null
    | undefined,
): string {
  if (
    runtime?.identityVerified &&
    runtime.transport === "http" &&
    runtime.activeEndpoint?.kind === "http"
  ) {
    return runtime.activeEndpoint.url;
  }
  return httpBaseUrlForDevice(device);
}

export function verifiedWifiHttpBaseUrl(
  info: DeviceInfoResponse,
  deviceId: string,
): string | null {
  const infoDeviceId = info.device.device_id?.trim().toLowerCase();
  const wifiIpv4 = info.device.wifi?.ipv4?.trim();
  if (!infoDeviceId || infoDeviceId !== deviceId || !wifiIpv4) {
    return null;
  }
  return `http://${wifiIpv4}`;
}

export function shortApiError(err: DeviceApiError): string {
  if (err.kind === "offline") {
    return "Offline: device unreachable";
  }
  if (err.kind === "name_resolution") {
    return "Name/Reachability: use verified IPv4";
  }
  if (err.kind === "browser_blocked") {
    return "Browser blocked: private-network access";
  }
  if (err.kind === "invalid_response") {
    return "Invalid response";
  }
  if (err.kind === "busy") {
    return "Busy";
  }
  return `API error: ${err.code}`;
}

export function createEmptyChannels(): Record<DeviceTransport, ChannelRuntime> {
  return {
    http: { lastOkAt: null, lastError: null },
    web_serial: { lastOkAt: null, lastError: null },
    local_usb: { lastOkAt: null, lastError: null },
  };
}

export function isDeviceInfoResponse(
  value: unknown,
): value is DeviceInfoResponse {
  if (!value || typeof value !== "object") {
    return false;
  }
  const device = (value as { device?: unknown }).device;
  return !!device && typeof device === "object";
}
