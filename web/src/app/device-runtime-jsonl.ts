import type {
  DeviceApiError,
  PowerConfigResponse,
  Result,
  SettingsResetResponse,
  WifiConfigResponse,
  WifiMutationResponse,
} from "../domain/deviceApi";
import {
  type JsonlRequest,
  nextJsonlRequestId,
} from "../domain/hardwareConsole";
import type { PortsResponse, UsbCDownstreamRoute } from "../domain/ports";

const JSONL_POWER_IDLE_BIAS_RUN_TIMEOUT_MS = 178_000;
const JSONL_POWER_CONFIG_TIMEOUT_MS = 20_000;

export type JsonlEnvelope<T> = {
  ok: boolean;
  result?: T;
  error?: { code: string; message: string; retryable: boolean };
};

export function jsonlTimeoutMsForMethod(
  method: string,
  params?: Record<string, unknown>,
): number | undefined {
  if (
    method === "power.config_set" ||
    method === "power.config_defaults" ||
    method === "power.runtime_set" ||
    method === "power.idle_bias_set" ||
    method === "power.idle_bias_clear"
  ) {
    return JSONL_POWER_CONFIG_TIMEOUT_MS;
  }
  if (method === "power.idle_bias_run") {
    return JSONL_POWER_IDLE_BIAS_RUN_TIMEOUT_MS;
  }
  if (
    method === "wifi.clear" ||
    (method === "settings.reset" && params?.scope === "wifi")
  ) {
    return 8_000;
  }
  return undefined;
}

export async function runQueuedDeviceRequest<T>(
  queues: Record<string, Promise<void>>,
  deviceId: string,
  run: () => Promise<T>,
): Promise<T> {
  const previous = queues[deviceId] ?? Promise.resolve();
  let releaseQueue: () => void = () => undefined;
  const current = new Promise<void>((resolve) => {
    releaseQueue = resolve;
  });
  const queued = previous.catch(() => undefined).then(() => current);
  queues[deviceId] = queued;
  await previous.catch(() => undefined);
  try {
    return await run();
  } finally {
    releaseQueue();
    if (queues[deviceId] === queued) {
      delete queues[deviceId];
    }
  }
}

export function runQueuedDeviceRequestWithAuthorization<T>(
  queues: Record<string, Promise<void>>,
  deviceId: string,
  getAuthorizationError: () => DeviceApiError | null,
  dispatch: () => Promise<Result<T>>,
): Promise<Result<T>> {
  return runQueuedDeviceRequest(queues, deviceId, async () => {
    const authorizationError = getAuthorizationError();
    return authorizationError
      ? { ok: false, error: authorizationError }
      : dispatch();
  });
}

const WIFI_CLEAR_VERIFY_DELAY_MS = 500;
const WIFI_CLEAR_VERIFY_RETRIES = 10;
const DEFAULT_USB_C_DOWNSTREAM_ROUTE: UsbCDownstreamRoute = "mcu";
const DEFAULT_FIXED_VOLTAGES_MV = [9000, 12000, 15000, 20000] as const;

function delayMs(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function isWifiClearLikeRequest(
  method: string,
  params?: Record<string, unknown>,
): boolean {
  return (
    method === "wifi.clear" ||
    (method === "settings.reset" && params?.scope === "wifi")
  );
}

function isOtherSettingsResetRequest(
  method: string,
  params?: Record<string, unknown>,
): boolean {
  return method === "settings.reset" && params?.scope === "other";
}

function wifiConfigIsCleared(value: unknown): boolean {
  if (!value || typeof value !== "object") {
    return false;
  }
  const wifi = value as Record<string, unknown>;
  return wifi.configured === false && wifi.psk_configured === false;
}

function wifiClearLikeSuccessValue(
  method: string,
): WifiMutationResponse | SettingsResetResponse {
  if (method === "settings.reset") {
    return { accepted: true, scope: "wifi", reboot_required: false };
  }
  return { accepted: true, reboot_required: false };
}

function otherSettingsResetSuccessValue(): SettingsResetResponse {
  return { accepted: true, scope: "other", wifi_preserved: true };
}

function defaultRouteIsRestored(value: unknown): boolean {
  if (!value || typeof value !== "object") {
    return false;
  }
  const ports = value as Partial<PortsResponse>;
  return (
    ports.hub?.usb_c_downstream_route === DEFAULT_USB_C_DOWNSTREAM_ROUTE &&
    ports.hub.usb_c_downstream_persisted === false
  );
}

function defaultFixedVoltagesAreRestored(value: unknown): boolean {
  if (
    !Array.isArray(value) ||
    value.length !== DEFAULT_FIXED_VOLTAGES_MV.length
  ) {
    return false;
  }
  return DEFAULT_FIXED_VOLTAGES_MV.every(
    (expected, index) => value[index] === expected,
  );
}

function defaultPowerConfigIsRestored(value: unknown): boolean {
  if (!value || typeof value !== "object") {
    return false;
  }
  const config = value as Partial<PowerConfigResponse>;
  const capability = config.capability;
  const protocols = capability?.protocols;
  const pd = capability?.pd;
  const manual = config.manual;
  if (!capability || !protocols || !pd || !manual) {
    return false;
  }
  return (
    config.hardware === "sw2303" &&
    config.persisted === false &&
    config.tps_mode === "auto_follow" &&
    config.light_load_mode === "pfm" &&
    config.sw2303_line_compensation === "50mohm" &&
    capability.profile === "full" &&
    capability.power_watts === 100 &&
    protocols.pd === true &&
    protocols.qc20 === true &&
    protocols.qc30 === true &&
    protocols.fcp === true &&
    protocols.afc === true &&
    protocols.scp === true &&
    protocols.pe20 === true &&
    protocols.bc12 === true &&
    protocols.sfcp === true &&
    pd.pps === true &&
    defaultFixedVoltagesAreRestored(pd.fixed_voltages_mv) &&
    manual.voltage_mv === 5000 &&
    manual.current_limit_ma === 1000 &&
    manual.usb_c_path_mode === "default" &&
    manual.tps_cdc_rise_mv === 0
  );
}

export async function recoverWifiClearLikeTimeout<T>(
  send: (request: JsonlRequest) => Promise<unknown>,
  method: string,
  params?: Record<string, unknown>,
): Promise<Result<T> | null> {
  if (
    !isWifiClearLikeRequest(method, params) &&
    !isOtherSettingsResetRequest(method, params)
  ) {
    return null;
  }
  for (let attempt = 0; attempt < WIFI_CLEAR_VERIFY_RETRIES; attempt += 1) {
    await delayMs(WIFI_CLEAR_VERIFY_DELAY_MS);
    if (isOtherSettingsResetRequest(method, params)) {
      try {
        const portsResponse = await send({
          id: nextJsonlRequestId(),
          method: "ports.get",
          timeoutMs: 1_000,
        });
        const portsEnvelope = portsResponse as JsonlEnvelope<PortsResponse>;
        const portsValue = portsEnvelope?.result ?? portsResponse;

        const powerResponse = await send({
          id: nextJsonlRequestId(),
          method: "power.config_get",
          timeoutMs: 1_000,
        });
        const powerEnvelope =
          powerResponse as JsonlEnvelope<PowerConfigResponse>;
        const powerValue = powerEnvelope?.result ?? powerResponse;

        if (
          defaultRouteIsRestored(portsValue) &&
          defaultPowerConfigIsRestored(powerValue)
        ) {
          return {
            ok: true,
            value: otherSettingsResetSuccessValue() as T,
          };
        }
      } catch {
        // Keep polling until the transport reports the restored default state.
      }
      continue;
    }
    try {
      const response = await send({
        id: nextJsonlRequestId(),
        method: "wifi.get",
        timeoutMs: 1_000,
      });
      const envelope = response as JsonlEnvelope<WifiConfigResponse>;
      const value = envelope?.result ?? response;
      if (wifiConfigIsCleared(value)) {
        return {
          ok: true,
          value: wifiClearLikeSuccessValue(method) as T,
        };
      }
    } catch {
      // Keep polling until the transport reports the cleared state or retries expire.
    }
  }
  return null;
}
