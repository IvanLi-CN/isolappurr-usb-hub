import { useCallback, useEffect, useRef, useState } from "react";
import type { DesktopAgent } from "../domain/desktopAgent";
import type { StoredDevice } from "../domain/devices";
import { forgetWebSerialDeviceTransport } from "../domain/webSerialLinks";
import type {
  DeviceRuntime,
  DeviceTransport,
  RuntimeIdentityBinding,
} from "./device-runtime-support";

/**
 * Mutable per-device runtime state shared by the device runtime subsystems:
 * the runtime map, its ref, per-device transport refs, and request queues.
 */
export function useDeviceRuntimeStore(devices: StoredDevice[]) {
  const [runtimeById, setRuntimeById] = useState<Record<string, DeviceRuntime>>(
    {},
  );
  const runtimeByIdRef = useRef(runtimeById);
  const identityBindingByDevice = useRef<
    Record<string, RuntimeIdentityBinding | undefined>
  >({});
  const devicesRef = useRef(devices);
  devicesRef.current = devices;
  const inflight = useRef<Set<string>>(new Set());
  const pollGeneration = useRef<Record<string, number>>({});
  const pendingPollBaseUrlByDevice = useRef<Record<string, string | undefined>>(
    {},
  );
  const invalidateDevicePoll = useCallback((deviceId: string) => {
    pollGeneration.current[deviceId] =
      (pollGeneration.current[deviceId] ?? 0) + 1;
  }, []);
  const clearActiveEndpoint = useCallback((deviceId: string) => {
    delete identityBindingByDevice.current[deviceId];
    setRuntimeById((prev) => {
      const current = prev[deviceId];
      if (!current || current.activeEndpoint === null) {
        return prev;
      }
      return {
        ...prev,
        [deviceId]: { ...current, activeEndpoint: null },
      };
    });
  }, []);
  const localUsbAgent = useRef<DesktopAgent | null>(null);
  const localUsbPortByDevice = useRef<Record<string, string>>({});
  const localUsbRequestQueues = useRef<Record<string, Promise<void>>>({});
  const httpRequestQueues = useRef<Record<string, Promise<void>>>({});
  const deviceMutationQueues = useRef<Record<string, Promise<void>>>({});
  const preferredTransportByDevice = useRef<Record<string, DeviceTransport>>(
    {},
  );
  useEffect(() => {
    runtimeByIdRef.current = runtimeById;
  }, [runtimeById]);

  useEffect(
    () => () => {
      for (const device of devicesRef.current) {
        forgetWebSerialDeviceTransport(device.id);
      }
    },
    [],
  );

  return {
    runtimeById,
    setRuntimeById,
    runtimeByIdRef,
    identityBindingByDevice,
    devicesRef,
    inflight,
    pollGeneration,
    pendingPollBaseUrlByDevice,
    invalidateDevicePoll,
    clearActiveEndpoint,
    localUsbAgent,
    localUsbPortByDevice,
    localUsbRequestQueues,
    httpRequestQueues,
    deviceMutationQueues,
    preferredTransportByDevice,
  };
}
