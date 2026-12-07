import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  forgetWebSerialDeviceTransport,
  getWebSerialDeviceTransport,
} from "../domain/webSerialLinks";
import { useToast } from "../ui/toast/ToastProvider";
import {
  DEMO_RUNTIME_SCOPE,
  getSharedCrossTabRuntimeCoordinator,
  LIVE_RUNTIME_SCOPE,
} from "./cross-tab-runtime";
import { useDemoMode } from "./demo-mode";
import { createDeviceRuntimeActions } from "./device-runtime-actions";
import { createSharedMutationController } from "./device-runtime-command-state";
import { useDeviceCommands } from "./device-runtime-commands";
import { DeviceRuntimeContext } from "./device-runtime-context";
import { useObservedPowerLockSync } from "./device-runtime-helpers";
import { useLocalUsbRequest } from "./device-runtime-local-usb-request";
import { useDevicePolling } from "./device-runtime-polling";
import { useDeviceRuntimePowerLock } from "./device-runtime-power-lock";
import { getStablePowerLockOwner } from "./device-runtime-power-lock-owner";
import { useDeviceRuntimeSession } from "./device-runtime-session";
import { useDeviceRuntimeStore } from "./device-runtime-store";
import {
  createEmptyChannels,
  type DeviceRuntime,
  type DeviceRuntimeContextValue,
  type DeviceTransport,
  isRuntimeIdentityVerifiedForBinding,
  RUNTIME_MUTATION_METHODS,
  resetDeviceRuntimeConnectionState,
  runtimeMutationDispatchError,
  runtimeMutationIdentityError,
  takeoverRecoveryError,
} from "./device-runtime-support";
import { useDeviceTransportDispatch } from "./device-runtime-transport-dispatch";
import { buildDeviceRuntimeContextValue } from "./device-runtime-value";
import { createWebSerialEndpointRequester } from "./device-runtime-web-serial";
import { useDevices } from "./devices-store";

export { useDeviceRuntime } from "./device-runtime-context";
export type {
  ActiveConnectionEndpoint,
  ConnectionPresentation,
  ConnectionState,
  DeviceTransport,
} from "./device-runtime-support";

export function DeviceRuntimeProvider({
  children,
}: {
  children: React.ReactNode;
}) {
  const { enabled: demoEnabled } = useDemoMode();
  return (
    <DeviceRuntimeScopeProvider
      key={demoEnabled ? DEMO_RUNTIME_SCOPE : LIVE_RUNTIME_SCOPE}
      demoEnabled={demoEnabled}
    >
      {children}
    </DeviceRuntimeScopeProvider>
  );
}

function DeviceRuntimeScopeProvider({
  children,
  demoEnabled,
}: {
  children: React.ReactNode;
  demoEnabled: boolean;
}) {
  const { devices, rebindHttpBaseUrl, updateDeviceNameCache } = useDevices();
  const coordinator = useMemo(
    () =>
      getSharedCrossTabRuntimeCoordinator(
        demoEnabled ? DEMO_RUNTIME_SCOPE : LIVE_RUNTIME_SCOPE,
      ),
    [demoEnabled],
  );
  const { pushToast } = useToast();
  const [now, setNow] = useState(() => Date.now());
  const {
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
  } = useDeviceRuntimeStore(devices);
  const {
    coordination,
    isLeader,
    isLeaderRef,
    rpcRequestHandlerRef,
    createRpcRequestId,
    requestLeaderRpc,
    requestControlTakeover,
  } = useDeviceRuntimeSession({
    coordinator,
    now,
    runtimeById,
    setNow,
    setRuntimeById,
  });
  const wasLeaderRef = useRef(coordination.role !== "follower");
  const getMutationDispatchAuthorizationError = useCallback(
    (method: string) =>
      runtimeMutationDispatchError(method, coordinator.hasCurrentLease()),
    [coordinator],
  );
  const getMutationDispatchIdentityError = useCallback(
    (
      deviceId: string,
      method: string,
      transport: DeviceTransport,
      binding: object | string | null | undefined,
    ) =>
      runtimeMutationIdentityError(
        method,
        isRuntimeIdentityVerifiedForBinding(
          runtimeByIdRef.current[deviceId],
          transport,
          identityBindingByDevice.current[deviceId],
          binding,
        ),
      ),
    [identityBindingByDevice, runtimeByIdRef],
  );
  const getMutationDispatchError = useCallback(
    (
      deviceId: string,
      method: string,
      transport: DeviceTransport,
      binding: object | string | null | undefined,
    ) =>
      getMutationDispatchAuthorizationError(method) ??
      getMutationDispatchIdentityError(deviceId, method, transport, binding),
    [getMutationDispatchAuthorizationError, getMutationDispatchIdentityError],
  );
  const requestWebSerialWithEndpoint = useMemo(
    () =>
      createWebSerialEndpointRequester({
        getDispatchAuthorizationError: getMutationDispatchAuthorizationError,
        getDispatchIdentityError: (deviceId, method, transport) => {
          if (
            RUNTIME_MUTATION_METHODS.has(method) &&
            getWebSerialDeviceTransport(deviceId) !== transport
          ) {
            return runtimeMutationIdentityError(method, false);
          }
          return getMutationDispatchIdentityError(
            deviceId,
            method,
            "web_serial",
            transport,
          );
        },
      }),
    [getMutationDispatchAuthorizationError, getMutationDispatchIdentityError],
  );

  useEffect(() => {
    if (wasLeaderRef.current && !isLeader) {
      localUsbAgent.current = null;
      localUsbPortByDevice.current = {};
      identityBindingByDevice.current = {};
      for (const device of devices) {
        invalidateDevicePoll(device.id);
        delete pendingPollBaseUrlByDevice.current[device.id];
        delete preferredTransportByDevice.current[device.id];
        forgetWebSerialDeviceTransport(device.id);
      }
      setRuntimeById((prev) => resetDeviceRuntimeConnectionState(prev));
    }
    wasLeaderRef.current = isLeader;
  }, [
    devices,
    identityBindingByDevice,
    invalidateDevicePoll,
    isLeader,
    localUsbAgent,
    localUsbPortByDevice,
    pendingPollBaseUrlByDevice,
    preferredTransportByDevice,
    setRuntimeById,
  ]);

  useEffect(() => {
    setRuntimeById((prev) => {
      const next: Record<string, DeviceRuntime> = { ...prev };
      const alive = new Set(devices.map((d) => d.id));
      for (const id of Object.keys(next)) {
        if (!alive.has(id)) {
          delete next[id];
          delete identityBindingByDevice.current[id];
          delete localUsbPortByDevice.current[id];
          delete pendingPollBaseUrlByDevice.current[id];
          delete localUsbRequestQueues.current[id];
          delete httpRequestQueues.current[id];
          delete deviceMutationQueues.current[id];
          delete preferredTransportByDevice.current[id];
        }
      }
      for (const d of devices) {
        if (!next[d.id]) {
          next[d.id] = {
            lastOkAt: null,
            lastError: null,
            transport: null,
            activeEndpoint: null,
            identityVerified: false,
            channels: createEmptyChannels(),
            hub: null,
            ports: null,
            pending: { port_a: false, port_c: false },
            powerConfig: null,
            idleBias: null,
            pdDiagnostics: null,
            revision: 0,
            command: null,
          };
        }
      }
      return next;
    });
  }, [
    deviceMutationQueues,
    devices,
    httpRequestQueues,
    identityBindingByDevice,
    localUsbPortByDevice,
    localUsbRequestQueues,
    pendingPollBaseUrlByDevice,
    preferredTransportByDevice,
    setRuntimeById,
  ]);
  const { runSharedMutation } = createSharedMutationController({
    canInvokeMutation: () => {
      if (coordinator.hasCurrentLease()) {
        return null;
      }
      return takeoverRecoveryError(
        "This browser tab no longer controls the device. Take over control and retry.",
      );
    },
    currentTabId: coordination.currentTabId,
    createRpcRequestId,
    deviceMutationQueues,
    tryAcquireMutationFence: (deviceId, requestId) =>
      coordinator.tryAcquireMutationFence(deviceId, requestId),
    releaseMutationFence: (deviceId, requestId) =>
      coordinator.releaseMutationFence(deviceId, requestId),
    renewMutationFence: (deviceId, requestId) =>
      coordinator.renewMutationFence(deviceId, requestId),
    runMutationWithFence: (deviceId, requestId, invoke) =>
      coordinator.runMutationWithFence(deviceId, requestId, invoke),
    setRuntimeById,
  });
  const syncObservedPowerLock = useObservedPowerLockSync();
  const { requestLocalUsb } = useLocalUsbRequest({
    clearActiveEndpoint,
    demoEnabled,
    devices,
    devicesRef,
    getMutationDispatchAuthorizationError,
    getMutationDispatchIdentityError,
    identityBindingByDevice,
    invalidateDevicePoll,
    localUsbAgent,
    localUsbPortByDevice,
    localUsbRequestQueues,
    runtimeByIdRef,
  });
  const {
    requestTransportWithEndpoint,
    requestTransport,
    markChannelResult,
    syncPowerConfigSnapshot,
    syncIdleBiasSnapshot,
    syncPdDiagnosticsSnapshot,
    orderedTransports,
  } = useDeviceTransportDispatch({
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
  });
  const { refreshDevice } = useDevicePolling({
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
  });
  const { deviceInfo, runDeviceCommand } = useDeviceCommands({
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
  });
  const refreshCanonicalPowerConfig = useDeviceRuntimePowerLock({
    devices,
    isLeader,
    runtimeByIdRef,
    runDeviceCommand,
    runSharedMutation,
    syncObservedPowerLock,
    syncPowerConfigSnapshot,
  });

  const {
    clearIdleBias,
    clearDeviceName,
    clearWifi,
    handleRuntimeRpcRequest,
    identify,
    idleBias,
    pdDiagnostics,
    powerConfig,
    reboot,
    replug,
    resetSettings,
    restoreDefaults,
    runIdleBias,
    savePowerConfig,
    saveWifiConfig,
    setIdleBias,
    setLock,
    setData,
    setDeviceName,
    setPower,
    setPowerRuntime,
    setRoute,
    wifiConfig,
  } = createDeviceRuntimeActions({
    coordinator,
    currentTabId: coordination.currentTabId,
    deviceInfo,
    devices,
    pushToast,
    requestLeaderRpc,
    refreshCanonicalPowerConfig,
    refreshDevice,
    invalidateDevicePoll,
    runDeviceCommand,
    runSharedMutation,
    runtimeByIdRef,
    setRuntimeById,
    syncIdleBiasSnapshot,
    syncObservedPowerLock,
    syncPdDiagnosticsSnapshot,
    syncPowerConfigSnapshot,
    updateDeviceNameCache,
  });
  rpcRequestHandlerRef.current = handleRuntimeRpcRequest;

  const value = useMemo<DeviceRuntimeContextValue>(() => {
    return buildDeviceRuntimeContextValue({
      now,
      devices,
      runtimeById,
      coordination,
      canControlHardware: true,
      powerLockOwner: getStablePowerLockOwner,
      requestControlTakeover,
      refreshDevice,
      deviceInfo,
      identify,
      wifiConfig,
      saveWifiConfig,
      clearWifiConfig: clearWifi,
      resetSettings,
      rebootDevice: reboot,
      pdDiagnostics,
      powerConfig,
      idleBias,
      savePowerConfig,
      restorePowerDefaults: restoreDefaults,
      setPowerLock: setLock,
      setPowerRuntime,
      setIdleBiasCorrection: setIdleBias,
      runIdleBiasCalibration: runIdleBias,
      clearIdleBiasCalibration: clearIdleBias,
      setPower,
      setData,
      replug,
      setUsbCDownstreamRoute: setRoute,
      setDeviceName,
      clearDeviceName,
    });
  }, [
    clearWifi,
    clearDeviceName,
    coordination,
    devices,
    deviceInfo,
    identify,
    idleBias,
    now,
    pdDiagnostics,
    powerConfig,
    reboot,
    refreshDevice,
    setDeviceName,
    replug,
    resetSettings,
    restoreDefaults,
    runtimeById,
    savePowerConfig,
    saveWifiConfig,
    setPowerRuntime,
    clearIdleBias,
    setLock,
    setIdleBias,
    setRoute,
    setData,
    setPower,
    runIdleBias,
    requestControlTakeover,
    wifiConfig,
  ]);

  return (
    <DeviceRuntimeContext.Provider value={value}>
      {children}
    </DeviceRuntimeContext.Provider>
  );
}
