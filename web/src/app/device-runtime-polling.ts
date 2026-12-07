import type { Dispatch, MutableRefObject, SetStateAction } from "react";
import { useCallback, useEffect, useRef } from "react";
import type { DeviceInfoResponse, Result } from "../domain/deviceApi";
import {
  type DeviceNameCache,
  deviceNameCacheFromInfo,
} from "../domain/deviceName";
import type { StoredDevice } from "../domain/devices";
import {
  FLASH_TRANSPORT_LOCK_ALL,
  isLocalUsbSuppressedForFlashDevice,
  subscribeFlashTransportLocks,
} from "../domain/flashTransportLocks";
import {
  getLocalUsbDeviceLink,
  subscribeLocalUsbDeviceLinks,
} from "../domain/localUsbLinks";
import { subscribeNetworkDeviceLinks } from "../domain/networkLinks";
import { type PortsResponse, runtimePortsFromResponse } from "../domain/ports";
import {
  getWebSerialDeviceTransport,
  subscribeWebSerialDeviceLinks,
} from "../domain/webSerialLinks";
import type { CrossTabRuntimeCoordinator } from "./cross-tab-runtime";
import {
  localUsbPortPathForDevice,
  resetLocalUsbRuntimeState,
  resetLocalUsbRuntimeStateForDevice,
} from "./device-runtime-local-usb";
import type { createRequestLeaderRpc } from "./device-runtime-rpc";
import {
  type ActiveConnectionEndpoint,
  type DeviceRuntime,
  type DeviceTransport,
  httpBaseUrlForDevice,
  httpRequestBaseUrlForDevice,
  isDeviceInfoResponse,
  isDevicePollCurrent,
  type RuntimeIdentityBinding,
  resolvePolledActiveEndpoint,
  takePendingDevicePollBaseUrl,
} from "./device-runtime-support";
import type { TransportDispatch } from "./device-runtime-transport-dispatch";
import { isLinkedTransportActive } from "./device-runtime-transport-selection";

/**
 * Device polling loop plus the link, transport-lock, and network subscriptions
 * that invalidate and re-run polls.
 */
export function useDevicePolling({
  clearActiveEndpoint,
  coordinator,
  devices,
  identityBindingByDevice,
  inflight,
  invalidateDevicePoll,
  isLeader,
  isLeaderRef,
  localUsbPortByDevice,
  markChannelResult,
  orderedTransports,
  pendingPollBaseUrlByDevice,
  pollGeneration,
  preferredTransportByDevice,
  requestLeaderRpc,
  requestTransportWithEndpoint,
  runtimeById,
  runtimeByIdRef,
  setNow,
  setRuntimeById,
  updateDeviceNameCache,
}: {
  clearActiveEndpoint: (deviceId: string) => void;
  coordinator: CrossTabRuntimeCoordinator;
  devices: StoredDevice[];
  identityBindingByDevice: MutableRefObject<
    Record<string, RuntimeIdentityBinding | undefined>
  >;
  inflight: MutableRefObject<Set<string>>;
  invalidateDevicePoll: (deviceId: string) => void;
  isLeader: boolean;
  isLeaderRef: MutableRefObject<boolean>;
  localUsbPortByDevice: MutableRefObject<Record<string, string>>;
  markChannelResult: (
    deviceId: string,
    transport: DeviceTransport,
    res: Result<unknown>,
  ) => void;
  orderedTransports: (deviceId: string) => DeviceTransport[];
  pendingPollBaseUrlByDevice: MutableRefObject<
    Record<string, string | undefined>
  >;
  pollGeneration: MutableRefObject<Record<string, number>>;
  preferredTransportByDevice: MutableRefObject<Record<string, DeviceTransport>>;
  requestLeaderRpc: ReturnType<typeof createRequestLeaderRpc>;
  requestTransportWithEndpoint: <T>(
    deviceId: string,
    baseUrl: string,
    transport: DeviceTransport,
    method: string,
    params?: Record<string, unknown>,
  ) => Promise<TransportDispatch<T>>;
  runtimeById: Record<string, DeviceRuntime>;
  runtimeByIdRef: MutableRefObject<Record<string, DeviceRuntime>>;
  setNow: Dispatch<SetStateAction<number>>;
  setRuntimeById: Dispatch<SetStateAction<Record<string, DeviceRuntime>>>;
  updateDeviceNameCache: (
    deviceId: string,
    cache: DeviceNameCache,
    hostname?: string,
  ) => Promise<void>;
}) {
  const pollDeviceRef = useRef<
    (
      deviceId: string,
      baseUrl: string,
      queueIfInFlight?: boolean,
    ) => Promise<void>
  >(() => Promise.resolve());
  const pollDevice = useCallback(
    async (deviceId: string, baseUrl: string, queueIfInFlight = false) => {
      if (inflight.current.has(deviceId)) {
        if (queueIfInFlight) {
          pendingPollBaseUrlByDevice.current[deviceId] = baseUrl;
        }
        return;
      }
      const generation = pollGeneration.current[deviceId] ?? 0;
      const isCurrentPoll = () =>
        isDevicePollCurrent(
          isLeaderRef.current && coordinator.hasCurrentLease(),
          generation,
          pollGeneration.current[deviceId] ?? 0,
        );
      inflight.current.add(deviceId);
      try {
        let res: Result<PortsResponse> | null = null;
        let transport: DeviceTransport | null = null;
        let identityVerified = false;
        let infoSnapshot: DeviceInfoResponse | undefined;
        let endpointSnapshot: ActiveConnectionEndpoint | null = null;
        let identityBindingSnapshot: RuntimeIdentityBinding | null = null;
        for (const candidate of orderedTransports(deviceId)) {
          const portsDispatch =
            await requestTransportWithEndpoint<PortsResponse>(
              deviceId,
              baseUrl,
              candidate,
              "ports.get",
            );
          if (!isCurrentPoll()) {
            return;
          }
          const candidateRes = portsDispatch.result;
          markChannelResult(deviceId, candidate, candidateRes);
          if (candidateRes.ok) {
            res = candidateRes;
            transport = candidate;
            preferredTransportByDevice.current[deviceId] = candidate;
            const infoDispatch =
              await requestTransportWithEndpoint<DeviceInfoResponse>(
                deviceId,
                baseUrl,
                candidate,
                "info",
              );
            if (!isCurrentPoll()) {
              return;
            }
            const infoRes = infoDispatch.result;
            identityVerified =
              infoRes.ok &&
              isDeviceInfoResponse(infoRes.value) &&
              infoRes.value.device.device_id?.trim().toLowerCase() ===
                deviceId.trim().toLowerCase();
            if (
              identityVerified &&
              infoRes.ok &&
              isDeviceInfoResponse(infoRes.value)
            ) {
              infoSnapshot = infoRes.value;
            }
            endpointSnapshot = resolvePolledActiveEndpoint({
              currentGeneration:
                (pollGeneration.current[deviceId] ?? 0) === generation,
              identityVerified,
              transportLocked: isLocalUsbSuppressedForFlashDevice(deviceId),
              portsBinding: portsDispatch.binding,
              infoBinding: infoDispatch.binding,
              portsEndpoint: portsDispatch.endpoint,
              infoEndpoint: infoDispatch.endpoint,
            });
            if (endpointSnapshot && portsDispatch.binding !== null) {
              identityBindingSnapshot = {
                transport: candidate,
                binding: portsDispatch.binding,
                endpoint: endpointSnapshot,
              };
            }
            break;
          }
          res = candidateRes;
        }
        if (!res) {
          return;
        }
        if (!isCurrentPoll()) {
          return;
        }
        const parsedRuntimePorts = res.ok
          ? runtimePortsFromResponse(res.value)
          : null;
        if (
          res.ok &&
          parsedRuntimePorts &&
          identityBindingSnapshot &&
          !isLocalUsbSuppressedForFlashDevice(deviceId)
        ) {
          identityBindingByDevice.current[deviceId] = identityBindingSnapshot;
        } else {
          delete identityBindingByDevice.current[deviceId];
        }
        setRuntimeById((prev) => {
          if (!isCurrentPoll()) {
            return prev;
          }
          const current = prev[deviceId];
          if (!current) {
            return prev;
          }
          if (res.ok) {
            const hub = res.value.hub
              ? {
                  ...res.value.hub,
                  capabilities:
                    res.value.hub.capabilities ?? res.value.capabilities,
                }
              : null;
            const ports = parsedRuntimePorts;
            if (!ports) {
              return {
                ...prev,
                [deviceId]: {
                  ...current,
                  lastError: {
                    kind: "invalid_response",
                    message:
                      "missing port_a or port_c in /api/v1/ports response",
                  },
                  activeEndpoint: null,
                },
              };
            }
            return {
              ...prev,
              [deviceId]: {
                ...current,
                lastOkAt: Date.now(),
                lastError: null,
                transport,
                identityVerified,
                activeEndpoint: isLocalUsbSuppressedForFlashDevice(deviceId)
                  ? null
                  : endpointSnapshot,
                deviceInfo: infoSnapshot ?? current.deviceInfo,
                hub,
                ports,
              },
            };
          }
          delete preferredTransportByDevice.current[deviceId];
          const hasWebSerialLink = Boolean(
            getWebSerialDeviceTransport(deviceId),
          );
          const hasLocalUsbLink = Boolean(getLocalUsbDeviceLink(deviceId));
          const stored = devices.find((device) => device.id === deviceId);
          const httpLinked =
            !!stored?.transports?.httpBaseUrl ||
            (stored ? !localUsbPortPathForDevice(stored) : false);
          const localUsbSuppressed =
            isLocalUsbSuppressedForFlashDevice(deviceId);
          const localUsbLinked =
            !localUsbSuppressed &&
            (Boolean(localUsbPortByDevice.current[deviceId]) ||
              hasLocalUsbLink ||
              Boolean(stored ? localUsbPortPathForDevice(stored) : null));
          const activeTransport = isLinkedTransportActive({
            transport: current.transport,
            httpLinked,
            localUsbLinked,
            webSerialLinked: hasWebSerialLink,
          })
            ? current.transport
            : null;
          return {
            ...prev,
            [deviceId]: {
              ...current,
              lastError: res.error,
              transport: activeTransport,
              activeEndpoint: null,
            },
          };
        });
        if (infoSnapshot && identityVerified) {
          const cache = deviceNameCacheFromInfo(infoSnapshot);
          if (cache.state !== "unknown") {
            void updateDeviceNameCache(
              deviceId,
              cache,
              infoSnapshot.device.hostname,
            );
          }
        }
      } finally {
        inflight.current.delete(deviceId);
        const retryBaseUrl = takePendingDevicePollBaseUrl(
          pendingPollBaseUrlByDevice.current,
          deviceId,
          (pollGeneration.current[deviceId] ?? 0) !== generation
            ? baseUrl
            : null,
        );
        if (isLeaderRef.current && retryBaseUrl) {
          void pollDeviceRef.current(deviceId, retryBaseUrl);
        }
      }
    },
    [
      devices,
      coordinator,
      identityBindingByDevice,
      inflight,
      isLeaderRef,
      localUsbPortByDevice,
      markChannelResult,
      orderedTransports,
      pendingPollBaseUrlByDevice,
      pollGeneration,
      preferredTransportByDevice,
      requestTransportWithEndpoint,
      setRuntimeById,
      updateDeviceNameCache,
    ],
  );
  useEffect(() => {
    pollDeviceRef.current = pollDevice;
  }, [pollDevice]);

  useEffect(() => {
    if (!isLeader) {
      return () => {};
    }
    return subscribeLocalUsbDeviceLinks((link) => {
      invalidateDevicePoll(link.deviceId);
      clearActiveEndpoint(link.deviceId);
      localUsbPortByDevice.current[link.deviceId] = link.portPath;
      preferredTransportByDevice.current[link.deviceId] = "local_usb";
      const device = devices.find((d) => d.id === link.deviceId);
      if (device) {
        void pollDevice(link.deviceId, httpBaseUrlForDevice(device));
      }
    });
  }, [
    clearActiveEndpoint,
    devices,
    invalidateDevicePoll,
    isLeader,
    localUsbPortByDevice,
    pollDevice,
    preferredTransportByDevice,
  ]);

  useEffect(() => {
    if (!isLeader) {
      return () => {};
    }
    return subscribeWebSerialDeviceLinks((link) => {
      invalidateDevicePoll(link.deviceId);
      clearActiveEndpoint(link.deviceId);
      if (link.transport) {
        preferredTransportByDevice.current[link.deviceId] = "web_serial";
      } else if (
        preferredTransportByDevice.current[link.deviceId] === "web_serial"
      ) {
        delete preferredTransportByDevice.current[link.deviceId];
      }
      const device = devices.find((d) => d.id === link.deviceId);
      if (device) {
        void pollDevice(link.deviceId, httpBaseUrlForDevice(device));
      }
    });
  }, [
    clearActiveEndpoint,
    devices,
    invalidateDevicePoll,
    isLeader,
    pollDevice,
    preferredTransportByDevice,
  ]);

  useEffect(() => {
    if (!isLeader) {
      return () => {};
    }
    return subscribeFlashTransportLocks((lock) => {
      if (lock.deviceId === FLASH_TRANSPORT_LOCK_ALL) {
        identityBindingByDevice.current = {};
        setRuntimeById((prev) => {
          const next = { ...prev };
          for (const [deviceId, current] of Object.entries(prev)) {
            if (current.activeEndpoint) {
              next[deviceId] = { ...current, activeEndpoint: null };
            }
          }
          return resetLocalUsbRuntimeState(next);
        });
        for (const device of devices) {
          invalidateDevicePoll(device.id);
          void pollDevice(device.id, httpBaseUrlForDevice(device));
        }
        return;
      }
      invalidateDevicePoll(lock.deviceId);
      clearActiveEndpoint(lock.deviceId);
      delete localUsbPortByDevice.current[lock.deviceId];
      if (lock.transport === "web_serial") {
        preferredTransportByDevice.current[lock.deviceId] = "web_serial";
      } else if (
        preferredTransportByDevice.current[lock.deviceId] === "web_serial"
      ) {
        delete preferredTransportByDevice.current[lock.deviceId];
      }
      setRuntimeById((prev) =>
        resetLocalUsbRuntimeStateForDevice(prev, lock.deviceId),
      );
      const device = devices.find(
        (candidate) => candidate.id === lock.deviceId,
      );
      if (device) {
        void pollDevice(lock.deviceId, httpBaseUrlForDevice(device));
      }
    });
  }, [
    clearActiveEndpoint,
    devices,
    identityBindingByDevice,
    invalidateDevicePoll,
    isLeader,
    localUsbPortByDevice,
    pollDevice,
    preferredTransportByDevice,
    setRuntimeById,
  ]);

  useEffect(() => {
    if (!isLeader) {
      return () => {};
    }
    return subscribeNetworkDeviceLinks((link) => {
      markChannelResult(link.deviceId, "http", {
        ok: true,
        value: { baseUrl: link.baseUrl },
      });
      const currentTransport = runtimeById[link.deviceId]?.transport;
      if (currentTransport && currentTransport !== "http") {
        return;
      }
      invalidateDevicePoll(link.deviceId);
      clearActiveEndpoint(link.deviceId);
      if (!currentTransport) {
        preferredTransportByDevice.current[link.deviceId] = "http";
      }
      void pollDevice(link.deviceId, link.baseUrl, true);
    });
  }, [
    clearActiveEndpoint,
    invalidateDevicePoll,
    isLeader,
    markChannelResult,
    pollDevice,
    preferredTransportByDevice,
    runtimeById,
  ]);

  useEffect(() => {
    if (!isLeader) {
      return () => {};
    }
    let cancelled = false;
    const tick = async () => {
      const nextNow = Date.now();
      setNow(nextNow);
      if (cancelled) {
        return;
      }
      await Promise.all(
        devices.map((d) =>
          pollDeviceRef.current(
            d.id,
            httpRequestBaseUrlForDevice(d, runtimeByIdRef.current[d.id]),
          ),
        ),
      );
    };

    void tick();
    const id = window.setInterval(tick, 1000);
    return () => {
      cancelled = true;
      window.clearInterval(id);
    };
  }, [devices, isLeader, runtimeByIdRef, setNow]);

  const refreshDevice = useCallback(
    async (deviceId: string) => {
      if (coordinator.hasActiveLeader()) {
        await requestLeaderRpc("refreshDevice", [deviceId]);
        return;
      }
      const device = devices.find((d) => d.id === deviceId);
      if (!device) {
        return;
      }
      await pollDevice(
        deviceId,
        httpRequestBaseUrlForDevice(device, runtimeById[deviceId]),
      );
    },
    [coordinator, devices, pollDevice, requestLeaderRpc, runtimeById],
  );

  return { refreshDevice };
}
