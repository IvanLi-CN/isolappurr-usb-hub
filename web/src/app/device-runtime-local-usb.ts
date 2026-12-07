import { type DesktopAgent, isDemoDesktopAgent } from "../domain/desktopAgent";
import type { DeviceApiError } from "../domain/deviceApi";
import type { StoredDevice } from "../domain/devices";
import {
  devdLocalUsbDeviceIdFromBaseUrl,
  LocalUsbAgentHttpError,
  LocalUsbDispatchAuthorizationError,
} from "../domain/hardwareConsole";
import type { DeviceRuntime } from "./device-runtime-support";

export function localUsbPortPathForDevice(device: StoredDevice): string | null {
  const portPath = device.transports?.localUsbPortPath?.trim();
  return portPath ? portPath : null;
}

export function localUsbDeviceIdForDevice(device: StoredDevice): string | null {
  return devdLocalUsbDeviceIdFromBaseUrl(device.baseUrl);
}

export function resolveLocalUsbTarget({
  deviceId,
  devices,
  cachedPortPath,
  linkedPortPath,
}: {
  deviceId: string;
  devices: StoredDevice[];
  cachedPortPath: string | null | undefined;
  linkedPortPath: string | null;
}):
  | { kind: "port_path"; portPath: string }
  | { kind: "devd_device"; deviceId: string }
  | null {
  if (cachedPortPath) {
    return { kind: "port_path", portPath: cachedPortPath };
  }
  if (linkedPortPath) {
    return { kind: "port_path", portPath: linkedPortPath };
  }
  const stored = devices.find((device) => device.id === deviceId);
  const devdDeviceId = stored ? localUsbDeviceIdForDevice(stored) : null;
  if (devdDeviceId) {
    return { kind: "devd_device", deviceId: devdDeviceId };
  }
  const storedPortPath = stored ? localUsbPortPathForDevice(stored) : null;
  if (storedPortPath) {
    return { kind: "port_path", portPath: storedPortPath };
  }
  return null;
}

export function shouldResetLocalUsbConnectionCache(err: unknown): boolean {
  if (err instanceof LocalUsbAgentHttpError) {
    return false;
  }
  const message = err instanceof Error ? err.message : String(err);
  return !message.includes("serial port is busy");
}

export function shouldReuseLocalUsbAgentForDemoMode(
  agent: DesktopAgent | null | undefined,
  demoEnabled: boolean,
): agent is DesktopAgent {
  if (!agent) {
    return false;
  }
  return isDemoDesktopAgent(agent) === demoEnabled;
}

export function resetLocalUsbRuntimeState(
  runtimeById: Record<string, DeviceRuntime>,
): Record<string, DeviceRuntime> {
  let changed = false;
  const next: Record<string, DeviceRuntime> = {};
  for (const [deviceId, runtime] of Object.entries(runtimeById)) {
    const transport =
      runtime.transport === "local_usb" ? null : runtime.transport;
    const activeEndpoint =
      runtime.activeEndpoint?.kind === "local_usb"
        ? null
        : runtime.activeEndpoint;
    const localUsbChannel =
      runtime.channels.local_usb.lastOkAt === null &&
      runtime.channels.local_usb.lastError === null
        ? runtime.channels.local_usb
        : { lastOkAt: null, lastError: null };
    if (
      transport !== runtime.transport ||
      activeEndpoint !== runtime.activeEndpoint ||
      localUsbChannel !== runtime.channels.local_usb
    ) {
      changed = true;
    }
    next[deviceId] = {
      ...runtime,
      transport,
      activeEndpoint,
      channels: {
        ...runtime.channels,
        local_usb: localUsbChannel,
      },
    };
  }
  return changed ? next : runtimeById;
}

export function resetLocalUsbRuntimeStateForDevice(
  runtimeById: Record<string, DeviceRuntime>,
  deviceId: string,
): Record<string, DeviceRuntime> {
  const current = runtimeById[deviceId];
  if (!current) {
    return runtimeById;
  }
  const transport =
    current.transport === "local_usb" ? null : current.transport;
  const activeEndpoint =
    current.activeEndpoint?.kind === "local_usb"
      ? null
      : current.activeEndpoint;
  const localUsbChannel =
    current.channels.local_usb.lastOkAt === null &&
    current.channels.local_usb.lastError === null
      ? current.channels.local_usb
      : { lastOkAt: null, lastError: null };
  if (
    transport === current.transport &&
    activeEndpoint === current.activeEndpoint &&
    localUsbChannel === current.channels.local_usb
  ) {
    return runtimeById;
  }
  return {
    ...runtimeById,
    [deviceId]: {
      ...current,
      transport,
      activeEndpoint,
      channels: {
        ...current.channels,
        local_usb: localUsbChannel,
      },
    },
  };
}

export function localUsbErrorToDeviceApiError(err: unknown): DeviceApiError {
  if (err instanceof LocalUsbDispatchAuthorizationError) {
    return err.deviceError;
  }
  if (err instanceof LocalUsbAgentHttpError) {
    if (err.status === 409 && err.code === "busy") {
      return { kind: "busy", message: err.message, retryable: true };
    }
    return {
      kind: "api_error",
      status: err.status,
      code: err.code,
      message: err.message,
      retryable: err.retryable,
    };
  }
  return {
    kind: "offline",
    message: err instanceof Error ? err.message : "Local USB request failed",
  };
}
