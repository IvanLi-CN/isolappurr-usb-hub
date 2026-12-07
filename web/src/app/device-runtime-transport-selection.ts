import type { StoredDevice } from "../domain/devices";
import { localUsbPortPathForDevice } from "./device-runtime-local-usb";
import type { DeviceRuntime, DeviceTransport } from "./device-runtime-support";

const TRANSPORTS: DeviceTransport[] = ["http", "web_serial", "local_usb"];

export function uniqueTransports(
  candidates: Array<DeviceTransport | null | undefined>,
): DeviceTransport[] {
  const seen = new Set<DeviceTransport>();
  const ordered: DeviceTransport[] = [];
  for (const candidate of candidates) {
    if (!candidate || seen.has(candidate)) {
      continue;
    }
    if (!TRANSPORTS.includes(candidate)) {
      continue;
    }
    seen.add(candidate);
    ordered.push(candidate);
  }
  return ordered;
}

export function orderedDeviceTransports({
  preferred,
  runtimeTransport,
  channelLastOkAt,
  httpLinked,
  localUsbLinked,
  webSerialLinked,
  preferLocalUsbFirst,
}: {
  preferred: DeviceTransport | null | undefined;
  runtimeTransport: DeviceTransport | null | undefined;
  channelLastOkAt:
    | Partial<Record<DeviceTransport, number | null>>
    | null
    | undefined;
  httpLinked: boolean;
  localUsbLinked: boolean;
  webSerialLinked: boolean;
  preferLocalUsbFirst: boolean;
}): DeviceTransport[] {
  const current = preferred ?? runtimeTransport;
  const active =
    current &&
    channelLastOkAt?.[current] &&
    ((current === "http" && httpLinked) ||
      (current === "local_usb" && localUsbLinked) ||
      (current === "web_serial" && webSerialLinked))
      ? current
      : null;

  return preferLocalUsbFirst
    ? uniqueTransports([
        active,
        localUsbLinked ? "local_usb" : null,
        httpLinked ? "http" : null,
        webSerialLinked ? "web_serial" : null,
      ])
    : uniqueTransports([
        active,
        httpLinked ? "http" : null,
        webSerialLinked ? "web_serial" : null,
        localUsbLinked ? "local_usb" : null,
      ]);
}

export function isLinkedTransportActive({
  transport,
  httpLinked,
  localUsbLinked,
  webSerialLinked,
}: {
  transport: DeviceTransport | null | undefined;
  httpLinked: boolean;
  localUsbLinked: boolean;
  webSerialLinked: boolean;
}): boolean {
  if (!transport) {
    return false;
  }
  if (transport === "http") {
    return httpLinked;
  }
  if (transport === "local_usb") {
    return localUsbLinked;
  }
  return webSerialLinked;
}

export function resolveOrderedDeviceTransports({
  deviceId,
  devices,
  runtime,
  preferred,
  localUsbPortPath,
  hasLocalUsbLink,
  hasWebSerialLink,
  localUsbSuppressed = false,
}: {
  deviceId: string;
  devices: StoredDevice[];
  runtime: DeviceRuntime | null | undefined;
  preferred: DeviceTransport | null | undefined;
  localUsbPortPath: string | null | undefined;
  hasLocalUsbLink: boolean;
  hasWebSerialLink: boolean;
  localUsbSuppressed?: boolean;
}): DeviceTransport[] {
  const stored = devices.find((device) => device.id === deviceId);
  const storedLocalUsbPortPath = stored
    ? localUsbPortPathForDevice(stored)
    : null;
  const httpLinked =
    !!stored?.transports?.httpBaseUrl ||
    (stored ? !localUsbPortPathForDevice(stored) : false);
  const localUsbReady =
    !localUsbSuppressed && (Boolean(localUsbPortPath) || hasLocalUsbLink);
  const localUsbLinked =
    !localUsbSuppressed && (localUsbReady || Boolean(storedLocalUsbPortPath));
  return orderedDeviceTransports({
    preferred,
    runtimeTransport: runtime?.transport ?? null,
    channelLastOkAt: runtime
      ? {
          http: runtime.channels.http.lastOkAt,
          web_serial: runtime.channels.web_serial.lastOkAt,
          local_usb: runtime.channels.local_usb.lastOkAt,
        }
      : null,
    httpLinked,
    localUsbLinked,
    webSerialLinked: hasWebSerialLink,
    preferLocalUsbFirst: localUsbReady,
  });
}

export function resolveActiveDeviceTransport({
  deviceId,
  devices,
  runtime,
  preferred,
  localUsbPortPath,
  hasLocalUsbLink,
  hasWebSerialLink,
  localUsbSuppressed = false,
}: {
  deviceId: string;
  devices: StoredDevice[];
  runtime: DeviceRuntime | null | undefined;
  preferred: DeviceTransport | null | undefined;
  localUsbPortPath: string | null | undefined;
  hasLocalUsbLink: boolean;
  hasWebSerialLink: boolean;
  localUsbSuppressed?: boolean;
}): DeviceTransport | null {
  const stored = devices.find((device) => device.id === deviceId);
  const storedLocalUsbPortPath = stored
    ? localUsbPortPathForDevice(stored)
    : null;
  const httpLinked =
    !!stored?.transports?.httpBaseUrl ||
    (stored ? !localUsbPortPathForDevice(stored) : false);
  const localUsbReady =
    !localUsbSuppressed && (Boolean(localUsbPortPath) || hasLocalUsbLink);
  const localUsbLinked =
    !localUsbSuppressed && (localUsbReady || Boolean(storedLocalUsbPortPath));
  const activeTransport = runtime?.transport ?? null;
  if (
    isLinkedTransportActive({
      transport: activeTransport,
      httpLinked,
      localUsbLinked,
      webSerialLinked: hasWebSerialLink,
    })
  ) {
    return activeTransport;
  }
  const next = orderedDeviceTransports({
    preferred,
    runtimeTransport: activeTransport,
    channelLastOkAt: runtime
      ? {
          http: runtime.channels.http.lastOkAt,
          web_serial: runtime.channels.web_serial.lastOkAt,
          local_usb: runtime.channels.local_usb.lastOkAt,
        }
      : null,
    httpLinked,
    localUsbLinked,
    webSerialLinked: hasWebSerialLink,
    preferLocalUsbFirst: localUsbReady,
  });
  return next[0] ?? null;
}

export type DeviceTransportBadgeState = "primary" | "connected" | "history";

export function resolveTransportBadgeState({
  candidate,
  activeTransport,
  channelOnline,
  linked,
  hasHistory,
}: {
  candidate: DeviceTransport;
  activeTransport: DeviceTransport | null;
  channelOnline: boolean;
  linked: boolean;
  hasHistory: boolean;
}): DeviceTransportBadgeState | null {
  if (!hasHistory && !linked) {
    return null;
  }
  if (candidate === activeTransport && linked && channelOnline) {
    return "primary";
  }
  if (linked && channelOnline) {
    return "connected";
  }
  return "history";
}
