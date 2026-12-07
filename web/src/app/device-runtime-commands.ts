import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import { useCallback } from "react";
import type {
  DeviceApiError,
  DeviceInfoResponse,
  PowerConfigResponse,
  Result,
} from "../domain/deviceApi";
import {
  type DeviceNameCache,
  deviceNameCacheFromInfo,
} from "../domain/deviceName";
import type { StoredDevice } from "../domain/devices";
import { getLocalUsbDeviceLink } from "../domain/localUsbLinks";
import { getWebSerialDeviceTransport } from "../domain/webSerialLinks";
import type { CrossTabRuntimeCoordinator } from "./cross-tab-runtime";
import { resolveLocalUsbTarget } from "./device-runtime-local-usb";
import type { createRequestLeaderRpc } from "./device-runtime-rpc";
import {
  type DeviceRuntime,
  type DeviceTransport,
  fenceRuntimeMutationResult,
  httpRequestBaseUrlForDevice,
  isDeviceInfoResponse,
  isRuntimeIdentityVerifiedForBinding,
  RUNTIME_MUTATION_METHODS,
  type RuntimeIdentityBinding,
  runtimeMutationIdentityError,
  verifiedWifiHttpBaseUrl,
} from "./device-runtime-support";
import { resolveActiveDeviceTransport } from "./device-runtime-transport-selection";

/**
 * One-shot device queries and transport-fallback command dispatch.
 */
export function useDeviceCommands({
  coordinator,
  devices,
  getMutationDispatchAuthorizationError,
  identityBindingByDevice,
  localUsbPortByDevice,
  markChannelResult,
  orderedTransports,
  preferredTransportByDevice,
  rebindHttpBaseUrl,
  requestLeaderRpc,
  requestTransport,
  runtimeById,
  setRuntimeById,
  updateDeviceNameCache,
}: {
  coordinator: CrossTabRuntimeCoordinator;
  devices: StoredDevice[];
  getMutationDispatchAuthorizationError: (
    method: string,
  ) => DeviceApiError | null;
  identityBindingByDevice: MutableRefObject<
    Record<string, RuntimeIdentityBinding | undefined>
  >;
  localUsbPortByDevice: MutableRefObject<Record<string, string>>;
  markChannelResult: (
    deviceId: string,
    transport: DeviceTransport,
    res: Result<unknown>,
  ) => void;
  orderedTransports: (deviceId: string) => DeviceTransport[];
  preferredTransportByDevice: MutableRefObject<Record<string, DeviceTransport>>;
  rebindHttpBaseUrl: (deviceId: string, httpBaseUrl: string) => Promise<void>;
  requestLeaderRpc: ReturnType<typeof createRequestLeaderRpc>;
  requestTransport: <T>(
    deviceId: string,
    baseUrl: string,
    transport: DeviceTransport,
    method: string,
    params?: Record<string, unknown>,
  ) => Promise<Result<T>>;
  runtimeById: Record<string, DeviceRuntime>;
  setRuntimeById: Dispatch<SetStateAction<Record<string, DeviceRuntime>>>;
  updateDeviceNameCache: (
    deviceId: string,
    cache: DeviceNameCache,
    hostname?: string,
  ) => Promise<void>;
}) {
  const deviceInfo = useCallback(
    async (deviceId: string): Promise<Result<DeviceInfoResponse>> => {
      if (coordinator.hasActiveLeader()) {
        return requestLeaderRpc("deviceInfo", [deviceId]);
      }
      const device = devices.find((d) => d.id === deviceId);
      const activeTransport = resolveActiveDeviceTransport({
        deviceId,
        devices,
        runtime: runtimeById[deviceId],
        preferred: preferredTransportByDevice.current[deviceId],
        localUsbPortPath: localUsbPortByDevice.current[deviceId],
        hasLocalUsbLink: Boolean(getLocalUsbDeviceLink(deviceId)),
        hasWebSerialLink: Boolean(getWebSerialDeviceTransport(deviceId)),
      });
      if (!device || !activeTransport) {
        return {
          ok: false,
          error: {
            kind: "offline",
            message: "device has no active transport",
          },
        };
      }
      const res = await requestTransport<DeviceInfoResponse>(
        deviceId,
        activeTransport === "http"
          ? httpRequestBaseUrlForDevice(device, runtimeById[deviceId])
          : device.baseUrl,
        activeTransport,
        "info",
      );
      const checked =
        res.ok && !isDeviceInfoResponse(res.value)
          ? ({
              ok: false,
              error: {
                kind: "invalid_response",
                message: "info response is missing device identity",
              },
            } satisfies Result<DeviceInfoResponse>)
          : res;
      markChannelResult(deviceId, activeTransport, checked);
      if (checked.ok) {
        const identityVerified =
          checked.value.device.device_id?.trim().toLowerCase() ===
          deviceId.trim().toLowerCase();
        setRuntimeById((prev) => {
          const current = prev[deviceId];
          if (
            !current ||
            (current.identityVerified === identityVerified &&
              current.deviceInfo === checked.value)
          ) {
            return prev;
          }
          return {
            ...prev,
            [deviceId]: {
              ...current,
              identityVerified,
              deviceInfo: checked.value,
            },
          };
        });
        if (identityVerified) {
          const cache = deviceNameCacheFromInfo(checked.value);
          if (cache.state !== "unknown") {
            void updateDeviceNameCache(
              deviceId,
              cache,
              checked.value.device.hostname,
            );
          }
        }
        preferredTransportByDevice.current[deviceId] = activeTransport;
        if (activeTransport === "http") {
          const rebound = verifiedWifiHttpBaseUrl(checked.value, deviceId);
          if (rebound) {
            void rebindHttpBaseUrl(deviceId, rebound);
          }
        }
      }
      return checked;
    },
    [
      coordinator,
      devices,
      localUsbPortByDevice,
      markChannelResult,
      preferredTransportByDevice,
      rebindHttpBaseUrl,
      requestLeaderRpc,
      requestTransport,
      runtimeById,
      setRuntimeById,
      updateDeviceNameCache,
    ],
  );

  const runDeviceCommand = useCallback(
    async <T>(
      deviceId: string,
      method: string,
      params?: Record<string, unknown>,
      allowedTransports?: DeviceTransport[],
    ): Promise<Result<T>> => {
      const device = devices.find((d) => d.id === deviceId);
      if (!device) {
        return {
          ok: false,
          error: { kind: "offline", message: "device not found" },
        };
      }
      let res: Result<T> | null = null;
      const transports = allowedTransports
        ? orderedTransports(deviceId).filter((transport) =>
            allowedTransports.includes(transport),
          )
        : orderedTransports(deviceId);
      if (transports.length === 0) {
        return {
          ok: false,
          error: {
            kind: "offline",
            message: "Web Serial or Local USB connection required",
          },
        };
      }
      for (const transport of transports) {
        const confirmedBinding = identityBindingByDevice.current[deviceId];
        let dispatchBinding: object | string | null = null;
        if (transport === "http") {
          dispatchBinding = httpRequestBaseUrlForDevice(
            device,
            runtimeById[deviceId],
          );
        } else if (transport === "web_serial") {
          dispatchBinding = getWebSerialDeviceTransport(deviceId);
        } else {
          const target = resolveLocalUsbTarget({
            deviceId,
            devices,
            cachedPortPath: localUsbPortByDevice.current[deviceId],
            linkedPortPath: getLocalUsbDeviceLink(deviceId),
          });
          dispatchBinding =
            target?.kind === "port_path"
              ? `port:${target.portPath}`
              : target
                ? (confirmedBinding?.binding ?? null)
                : null;
        }
        const identityError = runtimeMutationIdentityError(
          method,
          isRuntimeIdentityVerifiedForBinding(
            runtimeById[deviceId],
            transport,
            confirmedBinding,
            dispatchBinding,
          ),
        );
        if (identityError) {
          return { ok: false, error: identityError };
        }
        const authorizationError =
          getMutationDispatchAuthorizationError(method);
        if (authorizationError) {
          return {
            ok: false,
            error: authorizationError,
          };
        }
        const candidate = await requestTransport<T>(
          deviceId,
          transport === "http"
            ? httpRequestBaseUrlForDevice(device, runtimeById[deviceId])
            : device.baseUrl,
          transport,
          method,
          params,
        );
        const hasCurrentLease = coordinator.hasCurrentLease();
        if (RUNTIME_MUTATION_METHODS.has(method) && !hasCurrentLease) {
          const fencedResult = fenceRuntimeMutationResult(
            candidate,
            hasCurrentLease,
          );
          markChannelResult(deviceId, transport, fencedResult);
          return fencedResult;
        }
        markChannelResult(deviceId, transport, candidate);
        if (
          !candidate.ok &&
          candidate.error.kind === "busy" &&
          candidate.error.recovery === "takeover"
        ) {
          return candidate;
        }
        if (method === "identify") {
          res = candidate;
          const definitePreDispatchOffline =
            !candidate.ok &&
            candidate.error.kind === "offline" &&
            /web serial not connected|local usb service unavailable|local usb device not found|device has no active transport/i.test(
              candidate.error.message,
            );
          if (
            candidate.ok ||
            !definitePreDispatchOffline ||
            candidate.error.kind === "api_error" ||
            candidate.error.kind === "busy"
          ) {
            // Identify is side-effecting. Once a request may have reached the
            // device, never dispatch it through a fallback transport.
            break;
          }
          // Definite reachability/browser failures happened before dispatch;
          // continue to another usable transport.
          continue;
        }
        if (candidate.ok) {
          preferredTransportByDevice.current[deviceId] = transport;
          res = candidate;
          break;
        }
        res = candidate;
      }
      if (!res) {
        return {
          ok: false,
          error: { kind: "offline", message: "device has no active transport" },
        };
      }
      if (res.ok && method === "power.config_get") {
        const config = res.value as PowerConfigResponse;
        return {
          ok: true,
          value: {
            ...config,
            light_load_mode: config.light_load_mode === "fpwm" ? "fpwm" : "pfm",
          } as T,
        };
      }
      return res;
    },
    [
      coordinator,
      devices,
      getMutationDispatchAuthorizationError,
      identityBindingByDevice,
      localUsbPortByDevice,
      markChannelResult,
      orderedTransports,
      preferredTransportByDevice,
      requestTransport,
      runtimeById,
    ],
  );

  return { deviceInfo, runDeviceCommand };
}
