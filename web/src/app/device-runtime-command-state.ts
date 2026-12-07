import type { Dispatch, MutableRefObject, SetStateAction } from "react";

import type { DeviceApiError, Result } from "../domain/deviceApi";
import type { RuntimeRpcMethod } from "./cross-tab-runtime";
import { MUTATION_FENCE_RENEW_INTERVAL_MS } from "./cross-tab-runtime";
import { runQueuedDeviceRequest } from "./device-runtime-jsonl";
import type {
  DeviceRuntime,
  SharedRuntimeCommandKind,
} from "./device-runtime-support";

type UpdateRuntimeState = Dispatch<
  SetStateAction<Record<string, DeviceRuntime>>
>;

type CreateSharedMutationControllerParams = {
  currentTabId: string;
  createRpcRequestId: () => string;
  deviceMutationQueues: MutableRefObject<Record<string, Promise<void>>>;
  setRuntimeById: UpdateRuntimeState;
  canInvokeMutation?: () => DeviceApiError | null;
  tryAcquireMutationFence?: (
    deviceId: string,
    requestId: string,
  ) => Promise<boolean>;
  releaseMutationFence?: (
    deviceId: string,
    requestId: string,
  ) => void | Promise<void>;
  renewMutationFence?: (
    deviceId: string,
    requestId: string,
  ) => Promise<boolean>;
  runMutationWithFence?: <T>(
    deviceId: string,
    requestId: string,
    invoke: () => Promise<Result<T>>,
  ) => Promise<{ acquired: boolean; result?: Result<T> }>;
};

type UpdateDeviceCommandParams = {
  deviceId: string;
  setRuntimeById: UpdateRuntimeState;
};

function updateDeviceCommandState(
  { deviceId, setRuntimeById }: UpdateDeviceCommandParams,
  update: (
    current: DeviceRuntime,
  ) => Pick<DeviceRuntime, "revision" | "command"> | null,
) {
  setRuntimeById((prev) => {
    const current = prev[deviceId];
    if (!current) {
      return prev;
    }
    const next = update(current);
    if (!next) {
      return prev;
    }
    return {
      ...prev,
      [deviceId]: {
        ...current,
        revision: next.revision,
        command: next.command,
      },
    };
  });
}

function markDeviceCommandState({
  currentTabId,
  deviceId,
  kind,
  method,
  requestId,
  setRuntimeById,
  sourceTabId,
  state,
}: {
  currentTabId: string;
  deviceId: string;
  requestId: string;
  sourceTabId?: string;
  kind: SharedRuntimeCommandKind;
  method: string;
  state: "queued" | "running";
  setRuntimeById: UpdateRuntimeState;
}) {
  updateDeviceCommandState({ deviceId, setRuntimeById }, (current) => {
    const existingCommand =
      current.command?.requestId === requestId ? current.command : null;
    return {
      revision: current.revision,
      command: {
        requestId,
        deviceId,
        sourceTabId: sourceTabId ?? currentTabId,
        kind,
        method,
        state,
        queuedAt: existingCommand?.queuedAt ?? new Date().toISOString(),
        startedAt:
          state === "running"
            ? (existingCommand?.startedAt ?? new Date().toISOString())
            : null,
        finishedAt: null,
        revision: current.revision,
        errorMessage: null,
      },
    };
  });
}

function finishDeviceCommandState({
  deviceId,
  errorMessage,
  incrementRevision,
  requestId,
  setRuntimeById,
  succeeded,
}: {
  deviceId: string;
  requestId: string;
  succeeded: boolean;
  incrementRevision: boolean;
  errorMessage?: string | null;
  setRuntimeById: UpdateRuntimeState;
}) {
  updateDeviceCommandState({ deviceId, setRuntimeById }, (current) => {
    const nextRevision = incrementRevision
      ? current.revision + 1
      : current.revision;
    if (!current.command || current.command.requestId !== requestId) {
      return {
        revision: nextRevision,
        command: current.command,
      };
    }
    return {
      revision: nextRevision,
      command: {
        ...current.command,
        state: succeeded ? "done" : "failed",
        finishedAt: new Date().toISOString(),
        revision: nextRevision,
        errorMessage: errorMessage ?? null,
      },
    };
  });
}

export function createSharedMutationController({
  canInvokeMutation,
  currentTabId,
  createRpcRequestId,
  deviceMutationQueues,
  releaseMutationFence,
  setRuntimeById,
  tryAcquireMutationFence,
  renewMutationFence,
  runMutationWithFence,
}: CreateSharedMutationControllerParams) {
  const runSharedMutation = async <T>({
    deviceId,
    invoke,
    method,
    requestId = createRpcRequestId(),
    sourceTabId = currentTabId,
  }: {
    deviceId: string;
    method: RuntimeRpcMethod;
    invoke: () => Promise<Result<T>>;
    requestId?: string;
    sourceTabId?: string;
  }): Promise<Result<T>> => {
    markDeviceCommandState({
      currentTabId,
      deviceId,
      requestId,
      sourceTabId,
      kind: "mutation",
      method,
      state: "queued",
      setRuntimeById,
    });
    return runQueuedDeviceRequest(
      deviceMutationQueues.current,
      deviceId,
      async () => {
        markDeviceCommandState({
          currentTabId,
          deviceId,
          requestId,
          sourceTabId,
          kind: "mutation",
          method,
          state: "running",
          setRuntimeById,
        });
        const authorizationError = canInvokeMutation?.() ?? null;
        if (authorizationError) {
          finishDeviceCommandState({
            deviceId,
            requestId,
            succeeded: false,
            incrementRevision: false,
            errorMessage: authorizationError.message,
            setRuntimeById,
          });
          return { ok: false, error: authorizationError };
        }
        let invokedResult: Result<T>;
        if (runMutationWithFence) {
          let fenced: { acquired: boolean; result?: Result<T> };
          try {
            fenced = await runMutationWithFence(
              deviceId,
              requestId,
              async () => {
                const error = canInvokeMutation?.() ?? null;
                if (error) {
                  return { ok: false, error };
                }
                return invoke();
              },
            );
          } catch {
            fenced = { acquired: false };
          }
          if (!fenced.acquired) {
            const fenceError = {
              kind: "busy" as const,
              message:
                "Another browser tab is still completing a device mutation. Retry after it finishes.",
              retryable: true as const,
              recovery: "takeover" as const,
            };
            finishDeviceCommandState({
              deviceId,
              requestId,
              succeeded: false,
              incrementRevision: false,
              errorMessage: fenceError.message,
              setRuntimeById,
            });
            return { ok: false, error: fenceError };
          }
          invokedResult = fenced.result ?? {
            ok: false,
            error: {
              kind: "api_error",
              status: 500,
              code: "runtime_mutation_missing_result",
              message: "Device mutation did not return a result.",
              retryable: true,
            },
          };
        } else {
          if (tryAcquireMutationFence) {
            let acquired = false;
            try {
              acquired = await tryAcquireMutationFence(deviceId, requestId);
            } catch {
              acquired = false;
            }
            if (!acquired) {
              const fenceError = {
                kind: "busy" as const,
                message:
                  "Another browser tab is still completing a device mutation. Retry after it finishes.",
                retryable: true as const,
                recovery: "takeover" as const,
              };
              finishDeviceCommandState({
                deviceId,
                requestId,
                succeeded: false,
                incrementRevision: false,
                errorMessage: fenceError.message,
                setRuntimeById,
              });
              return { ok: false, error: fenceError };
            }
          }
          const postFenceAuthorizationError = canInvokeMutation?.() ?? null;
          if (postFenceAuthorizationError) {
            await releaseMutationFence?.(deviceId, requestId);
            finishDeviceCommandState({
              deviceId,
              requestId,
              succeeded: false,
              incrementRevision: false,
              errorMessage: postFenceAuthorizationError.message,
              setRuntimeById,
            });
            return { ok: false, error: postFenceAuthorizationError };
          }
          let fenceRenewalTimer: ReturnType<typeof setInterval> | null = null;
          if (renewMutationFence) {
            fenceRenewalTimer = setInterval(() => {
              void renewMutationFence(deviceId, requestId).catch(
                () => undefined,
              );
            }, MUTATION_FENCE_RENEW_INTERVAL_MS);
          }
          try {
            invokedResult = await invoke();
          } catch (caught) {
            invokedResult = {
              ok: false,
              error: {
                kind: "api_error",
                status: 500,
                code: "runtime_mutation_failed",
                message:
                  caught instanceof Error
                    ? caught.message
                    : "Device mutation failed.",
                retryable: true,
              },
            };
          } finally {
            if (fenceRenewalTimer !== null) {
              clearInterval(fenceRenewalTimer);
            }
            await releaseMutationFence?.(deviceId, requestId);
          }
        }
        const postInvokeAuthorizationError = canInvokeMutation?.() ?? null;
        const result: Result<T> = postInvokeAuthorizationError
          ? { ok: false, error: postInvokeAuthorizationError }
          : invokedResult;
        finishDeviceCommandState({
          deviceId,
          requestId,
          succeeded: result.ok,
          incrementRevision: result.ok,
          errorMessage: result.ok ? null : result.error.message,
          setRuntimeById,
        });
        return result;
      },
    );
  };

  return {
    runSharedMutation,
  };
}
