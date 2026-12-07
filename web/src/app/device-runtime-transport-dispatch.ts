import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import { useCallback } from "react";
import type {
  DeviceApiError,
  IdleBiasResponse,
  PdDiagnosticsResponse,
  PowerConfigResponse,
  Result,
} from "../domain/deviceApi";
import type { StoredDevice } from "../domain/devices";
import { isLocalUsbSuppressedForFlashDevice } from "../domain/flashTransportLocks";
import { getLocalUsbDeviceLink } from "../domain/localUsbLinks";
import { getWebSerialDeviceTransport } from "../domain/webSerialLinks";
import { runQueuedDeviceRequestWithAuthorization } from "./device-runtime-jsonl";
import {
  markDeviceRuntimeChannel,
  syncDeviceRuntimeIdleBias,
  syncDeviceRuntimePdDiagnostics,
  syncDeviceRuntimePowerConfig,
} from "./device-runtime-snapshots";
import {
  type ActiveConnectionEndpoint,
  type DeviceRuntime,
  type DeviceTransport,
  RUNTIME_MUTATION_METHODS,
  runtimeMutationIdentityError,
} from "./device-runtime-support";
import { requestHttpTransport } from "./device-runtime-transport";
import { resolveOrderedDeviceTransports } from "./device-runtime-transport-selection";

export type TransportDispatch<T> = {
  result: Result<T>;
  binding: object | string | null;
  endpoint: ActiveConnectionEndpoint | null;
};

/**
 * Transport-agnostic request dispatch plus the per-device channel and
 * snapshot bookkeeping that every dispatch path shares.
 */
export function useDeviceTransportDispatch({
  devices,
  devicesRef,
  getMutationDispatchError,
  httpRequestQueues,
  localUsbPortByDevice,
  preferredTransportByDevice,
  requestLocalUsb,
  requestWebSerialWithEndpoint,
  runtimeById,
  setRuntimeById,
}: {
  devices: StoredDevice[];
  devicesRef: MutableRefObject<StoredDevice[]>;
  getMutationDispatchError: (
    deviceId: string,
    method: string,
    transport: DeviceTransport,
    binding: object | string | null | undefined,
  ) => DeviceApiError | null;
  httpRequestQueues: MutableRefObject<Record<string, Promise<void>>>;
  localUsbPortByDevice: MutableRefObject<Record<string, string>>;
  preferredTransportByDevice: MutableRefObject<Record<string, DeviceTransport>>;
  requestLocalUsb: <T>(
    deviceId: string,
    method: string,
    params?: Record<string, unknown>,
  ) => Promise<TransportDispatch<T>>;
  requestWebSerialWithEndpoint: <T>(
    deviceId: string,
    method: string,
    params?: Record<string, unknown>,
  ) => Promise<TransportDispatch<T>>;
  runtimeById: Record<string, DeviceRuntime>;
  setRuntimeById: Dispatch<SetStateAction<Record<string, DeviceRuntime>>>;
}) {
  const requestTransportWithEndpoint = useCallback(
    async <T>(
      deviceId: string,
      baseUrl: string,
      transport: DeviceTransport,
      method: string,
      params?: Record<string, unknown>,
    ): Promise<TransportDispatch<T>> => {
      if (transport === "http") {
        const result = await runQueuedDeviceRequestWithAuthorization(
          httpRequestQueues.current,
          deviceId,
          () => {
            const currentDevice = devicesRef.current.find(
              (device) => device.id === deviceId,
            );
            if (RUNTIME_MUTATION_METHODS.has(method) && !currentDevice) {
              return runtimeMutationIdentityError(method, false);
            }
            return getMutationDispatchError(deviceId, method, "http", baseUrl);
          },
          () => requestHttpTransport<T>(baseUrl, method, params),
        );
        return {
          result,
          binding: baseUrl,
          endpoint:
            result.ok && baseUrl.trim()
              ? { kind: "http", url: baseUrl.trim() }
              : null,
        };
      }
      if (transport === "web_serial") {
        return requestWebSerialWithEndpoint<T>(deviceId, method, params);
      }
      return requestLocalUsb<T>(deviceId, method, params);
    },
    [
      devicesRef,
      getMutationDispatchError,
      httpRequestQueues,
      requestLocalUsb,
      requestWebSerialWithEndpoint,
    ],
  );

  const requestTransport = useCallback(
    async <T>(
      deviceId: string,
      baseUrl: string,
      transport: DeviceTransport,
      method: string,
      params?: Record<string, unknown>,
    ): Promise<Result<T>> =>
      (
        await requestTransportWithEndpoint<T>(
          deviceId,
          baseUrl,
          transport,
          method,
          params,
        )
      ).result,
    [requestTransportWithEndpoint],
  );

  const markChannelResult = useCallback(
    (deviceId: string, transport: DeviceTransport, res: Result<unknown>) => {
      markDeviceRuntimeChannel(setRuntimeById, deviceId, transport, res);
    },
    [setRuntimeById],
  );

  const syncPowerConfigSnapshot = useCallback(
    (deviceId: string, nextConfig: PowerConfigResponse) => {
      syncDeviceRuntimePowerConfig(setRuntimeById, deviceId, nextConfig);
    },
    [setRuntimeById],
  );

  const syncIdleBiasSnapshot = useCallback(
    (deviceId: string, nextIdleBias: IdleBiasResponse) => {
      syncDeviceRuntimeIdleBias(setRuntimeById, deviceId, nextIdleBias);
    },
    [setRuntimeById],
  );

  const syncPdDiagnosticsSnapshot = useCallback(
    (deviceId: string, nextPdDiagnostics: PdDiagnosticsResponse) => {
      syncDeviceRuntimePdDiagnostics(
        setRuntimeById,
        deviceId,
        nextPdDiagnostics,
      );
    },
    [setRuntimeById],
  );

  const orderedTransports = useCallback(
    (deviceId: string): DeviceTransport[] => {
      return resolveOrderedDeviceTransports({
        deviceId,
        devices,
        runtime: runtimeById[deviceId],
        preferred: preferredTransportByDevice.current[deviceId],
        localUsbPortPath: localUsbPortByDevice.current[deviceId],
        hasLocalUsbLink: Boolean(getLocalUsbDeviceLink(deviceId)),
        hasWebSerialLink: Boolean(getWebSerialDeviceTransport(deviceId)),
        localUsbSuppressed: isLocalUsbSuppressedForFlashDevice(deviceId),
      });
    },
    [devices, localUsbPortByDevice, preferredTransportByDevice, runtimeById],
  );

  return {
    requestTransportWithEndpoint,
    requestTransport,
    markChannelResult,
    syncPowerConfigSnapshot,
    syncIdleBiasSnapshot,
    syncPdDiagnosticsSnapshot,
    orderedTransports,
  };
}
