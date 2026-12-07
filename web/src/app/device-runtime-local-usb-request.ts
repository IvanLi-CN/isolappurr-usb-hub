import type { MutableRefObject } from "react";
import { useCallback } from "react";
import {
  createDemoDesktopAgent,
  type DesktopAgent,
  tryBootstrapDesktopAgent,
} from "../domain/desktopAgent";
import type { DeviceApiError, Result } from "../domain/deviceApi";
import type { StoredDevice } from "../domain/devices";
import {
  nextJsonlRequestId,
  sendDevdLocalUsbJsonlRequest,
  sendDevdLocalUsbJsonlRequestWithPortPath,
  sendLocalUsbJsonlRequest,
} from "../domain/hardwareConsole";
import { getLocalUsbDeviceLink } from "../domain/localUsbLinks";
import {
  type JsonlEnvelope,
  jsonlTimeoutMsForMethod,
  recoverWifiClearLikeTimeout,
  runQueuedDeviceRequestWithAuthorization,
} from "./device-runtime-jsonl";
import {
  localUsbErrorToDeviceApiError,
  resolveLocalUsbTarget,
  shouldResetLocalUsbConnectionCache,
  shouldReuseLocalUsbAgentForDemoMode,
} from "./device-runtime-local-usb";
import {
  type DeviceRuntime,
  type DeviceTransport,
  RUNTIME_MUTATION_METHODS,
  type RuntimeIdentityBinding,
  runtimeMutationIdentityError,
} from "./device-runtime-support";
import type { TransportDispatch } from "./device-runtime-transport-dispatch";

/**
 * Local USB (desktop agent) request dispatch: agent bootstrap, target
 * resolution, JSONL request queueing, and transport fallback.
 */
export function useLocalUsbRequest({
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
}: {
  clearActiveEndpoint: (deviceId: string) => void;
  demoEnabled: boolean;
  devices: StoredDevice[];
  devicesRef: MutableRefObject<StoredDevice[]>;
  getMutationDispatchAuthorizationError: (
    method: string,
  ) => DeviceApiError | null;
  getMutationDispatchIdentityError: (
    deviceId: string,
    method: string,
    transport: DeviceTransport,
    binding: object | string | null | undefined,
  ) => DeviceApiError | null;
  identityBindingByDevice: MutableRefObject<
    Record<string, RuntimeIdentityBinding | undefined>
  >;
  invalidateDevicePoll: (deviceId: string) => void;
  localUsbAgent: MutableRefObject<DesktopAgent | null>;
  localUsbPortByDevice: MutableRefObject<Record<string, string>>;
  localUsbRequestQueues: MutableRefObject<Record<string, Promise<void>>>;
  runtimeByIdRef: MutableRefObject<Record<string, DeviceRuntime>>;
}) {
  const getLocalUsbAgent =
    useCallback(async (): Promise<DesktopAgent | null> => {
      if (
        shouldReuseLocalUsbAgentForDemoMode(localUsbAgent.current, demoEnabled)
      ) {
        return localUsbAgent.current;
      }
      localUsbAgent.current = null;
      const agent = demoEnabled
        ? createDemoDesktopAgent()
        : await tryBootstrapDesktopAgent();
      localUsbAgent.current = agent;
      return agent;
    }, [demoEnabled, localUsbAgent]);
  const requestLocalUsb = useCallback(
    async <T>(
      deviceId: string,
      method: string,
      params?: Record<string, unknown>,
    ): Promise<TransportDispatch<T>> => {
      const agent = await getLocalUsbAgent();
      if (!agent) {
        return {
          result: {
            ok: false,
            error: {
              kind: "offline",
              message: "Local USB service unavailable",
            },
          },
          binding: null,
          endpoint: null,
        };
      }
      const target = resolveLocalUsbTarget({
        deviceId,
        devices,
        cachedPortPath: localUsbPortByDevice.current[deviceId],
        linkedPortPath: getLocalUsbDeviceLink(deviceId),
      });
      if (target?.kind === "port_path") {
        localUsbPortByDevice.current[deviceId] = target.portPath;
      }
      if (!target) {
        return {
          result: {
            ok: false,
            error: {
              kind: "offline",
              message: "Local USB device not found",
            },
          },
          binding: null,
          endpoint: null,
        };
      }
      const getLocalUsbDispatchError = (portPath?: string | null) => {
        const authorizationError =
          getMutationDispatchAuthorizationError(method);
        if (authorizationError || !RUNTIME_MUTATION_METHODS.has(method)) {
          return authorizationError;
        }
        const currentTarget = resolveLocalUsbTarget({
          deviceId,
          devices: devicesRef.current,
          cachedPortPath: localUsbPortByDevice.current[deviceId],
          linkedPortPath: getLocalUsbDeviceLink(deviceId),
        });
        const sameTarget =
          currentTarget?.kind === target.kind &&
          (target.kind === "port_path"
            ? currentTarget.kind === "port_path" &&
              currentTarget.portPath === target.portPath
            : currentTarget.kind === "devd_device" &&
              currentTarget.deviceId === target.deviceId);
        if (
          !sameTarget ||
          (target.kind === "port_path" &&
            portPath !== undefined &&
            portPath !== target.portPath)
        ) {
          return runtimeMutationIdentityError(method, false);
        }
        const binding =
          portPath === undefined
            ? identityBindingByDevice.current[deviceId]?.binding
            : portPath
              ? `port:${portPath}`
              : null;
        return getMutationDispatchIdentityError(
          deviceId,
          method,
          "local_usb",
          binding,
        );
      };
      const timeoutMs = jsonlTimeoutMsForMethod(method, params);
      const queued = await runQueuedDeviceRequestWithAuthorization(
        localUsbRequestQueues.current,
        deviceId,
        () =>
          getLocalUsbDispatchError(
            target.kind === "port_path" ? target.portPath : undefined,
          ),
        async (): Promise<Result<TransportDispatch<T>>> => {
          let caughtError: unknown = null;
          let portPath = target.kind === "port_path" ? target.portPath : null;
          let binding: string | null = portPath
            ? `port:${portPath}`
            : target.kind === "devd_device"
              ? `devd:${target.deviceId}`
              : null;
          try {
            const request = {
              id: nextJsonlRequestId(),
              method,
              params,
              timeoutMs,
            };
            let response: unknown;
            if (target.kind === "devd_device") {
              const dispatched = await sendDevdLocalUsbJsonlRequestWithPortPath(
                agent,
                target.deviceId,
                request,
                getLocalUsbDispatchError,
              );
              response = dispatched.response;
              portPath = dispatched.portPath;
              binding = portPath ? `port:${portPath}` : binding;
            } else {
              response = await sendLocalUsbJsonlRequest(
                agent,
                target.portPath,
                request,
                getLocalUsbDispatchError,
              );
            }
            const envelope = response as JsonlEnvelope<T>;
            if (envelope?.ok && envelope.result !== undefined) {
              const result = { ok: true, value: envelope.result } as const;
              return {
                ok: true,
                value: {
                  result,
                  binding,
                  endpoint: portPath ? { kind: "local_usb", portPath } : null,
                },
              };
            }
            return {
              ok: true,
              value: {
                result: {
                  ok: false,
                  error: {
                    kind: "api_error",
                    status: 500,
                    code: envelope?.error?.code ?? "local_usb_error",
                    message:
                      envelope?.error?.message ?? "Local USB request failed",
                    retryable: envelope?.error?.retryable ?? false,
                  },
                },
                binding,
                endpoint: null,
              },
            };
          } catch (err) {
            caughtError = err;
          }
          const recovered = await recoverWifiClearLikeTimeout<T>(
            async (request) =>
              target.kind === "devd_device"
                ? await sendDevdLocalUsbJsonlRequest(
                    agent,
                    target.deviceId,
                    request,
                    getLocalUsbDispatchError,
                  )
                : await sendLocalUsbJsonlRequest(
                    agent,
                    target.portPath,
                    request,
                    getLocalUsbDispatchError,
                  ),
            method,
            params,
          );
          if (recovered) {
            return {
              ok: true,
              value: {
                result: recovered,
                binding,
                endpoint:
                  recovered.ok && portPath
                    ? { kind: "local_usb", portPath }
                    : null,
              },
            };
          }
          if (shouldResetLocalUsbConnectionCache(caughtError)) {
            localUsbAgent.current = null;
            delete localUsbPortByDevice.current[deviceId];
            if (runtimeByIdRef.current[deviceId]?.transport === "local_usb") {
              invalidateDevicePoll(deviceId);
              clearActiveEndpoint(deviceId);
            }
          }
          return {
            ok: true,
            value: {
              result: {
                ok: false,
                error: localUsbErrorToDeviceApiError(caughtError),
              },
              binding,
              endpoint: null,
            },
          };
        },
      );
      return queued.ok
        ? queued.value
        : { result: queued, binding: null, endpoint: null };
    },
    [
      clearActiveEndpoint,
      devices,
      devicesRef,
      getLocalUsbAgent,
      getMutationDispatchAuthorizationError,
      getMutationDispatchIdentityError,
      identityBindingByDevice,
      invalidateDevicePoll,
      localUsbAgent,
      localUsbPortByDevice,
      localUsbRequestQueues,
      runtimeByIdRef,
    ],
  );

  return { requestLocalUsb };
}
