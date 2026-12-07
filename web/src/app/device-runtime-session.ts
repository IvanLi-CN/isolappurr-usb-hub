import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  type CrossTabRuntimeCoordinator,
  type CrossTabRuntimeLeaseState,
  isCurrentLeaderSnapshot,
  type RuntimeChannelMessage,
} from "./cross-tab-runtime";
import { createRuntimeRpcRequestId } from "./device-runtime-helpers";
import {
  createRequestLeaderRpc,
  type PendingRuntimeRpc,
  settlePendingRuntimeRpc,
} from "./device-runtime-rpc";
import type { DeviceRuntime } from "./device-runtime-support";

/**
 * Cross-tab session plumbing: lease state, snapshot hydration and publication,
 * and leader remote-procedure routing.
 */
export function useDeviceRuntimeSession({
  coordinator,
  now,
  runtimeById,
  setNow,
  setRuntimeById,
}: {
  coordinator: CrossTabRuntimeCoordinator;
  now: number;
  runtimeById: Record<string, DeviceRuntime>;
  setNow: React.Dispatch<React.SetStateAction<number>>;
  setRuntimeById: React.Dispatch<
    React.SetStateAction<Record<string, DeviceRuntime>>
  >;
}) {
  const snapshotHydratedFor = useRef<CrossTabRuntimeCoordinator | null>(null);
  const [coordination, setCoordination] = useState(() =>
    coordinator.getLeaseState(),
  );
  const pendingRpc = useRef<Record<string, PendingRuntimeRpc>>({});
  const rpcRequestHandlerRef = useRef<
    | ((
        message: Extract<
          RuntimeChannelMessage,
          { type: "runtime-rpc-request" }
        >,
      ) => Promise<void>)
    | null
  >(null);
  const isLeader = coordination.role !== "follower";
  const isLeaderRef = useRef(isLeader);
  isLeaderRef.current = isLeader;
  useEffect(() => {
    const currentTabId = coordinator.getTabId();
    coordinator.start();
    if (snapshotHydratedFor.current !== coordinator) {
      snapshotHydratedFor.current = coordinator;
      const cachedSnapshot = coordinator.readSnapshot();
      if (
        cachedSnapshot &&
        isCurrentLeaderSnapshot(
          cachedSnapshot.originTabId,
          coordinator.getLeaseState(),
        )
      ) {
        setNow(cachedSnapshot.now);
        setRuntimeById(cachedSnapshot.runtimeById);
      }
    }
    const unsubscribeLease = coordinator.subscribeLease(setCoordination);
    const unsubscribeMessages = coordinator.subscribeMessages((message) => {
      if (
        message.type === "runtime-snapshot" &&
        message.originTabId !== currentTabId &&
        !isLeaderRef.current &&
        message.snapshot.originTabId === message.originTabId &&
        isCurrentLeaderSnapshot(
          message.originTabId,
          coordinator.getLeaseState(),
        )
      ) {
        setNow(message.snapshot.now);
        setRuntimeById(message.snapshot.runtimeById);
        return;
      }
      if (
        message.type === "runtime-rpc-response" &&
        message.targetTabId === currentTabId
      ) {
        settlePendingRuntimeRpc(
          pendingRpc,
          message.requestId,
          message.result,
          window.clearTimeout,
        );
        return;
      }
      if (message.type === "runtime-rpc-request" && isLeaderRef.current) {
        void rpcRequestHandlerRef.current?.(message);
      }
    });
    return () => {
      unsubscribeMessages();
      unsubscribeLease();
      coordinator.stop();
    };
  }, [coordinator, setNow, setRuntimeById]);

  useEffect(() => {
    if (!isLeader) {
      return;
    }
    coordinator.publishSnapshot({
      at: new Date().toISOString(),
      originTabId: coordination.currentTabId,
      now,
      runtimeById,
    });
  }, [coordinator, coordination.currentTabId, isLeader, now, runtimeById]);

  const createRpcRequestId = createRuntimeRpcRequestId;

  const requestLeaderRpc = useMemo(
    () =>
      createRequestLeaderRpc({
        coordinator,
        currentTabId: coordination.currentTabId,
        createRpcRequestId,
        pendingRpc,
      }),
    [coordinator, coordination.currentTabId, createRpcRequestId],
  );
  const requestControlTakeover =
    useCallback(async (): Promise<CrossTabRuntimeLeaseState> => {
      await coordinator.requestTakeover();
      return coordinator.getLeaseState();
    }, [coordinator]);

  return {
    coordination,
    isLeader,
    isLeaderRef,
    rpcRequestHandlerRef,
    createRpcRequestId,
    requestLeaderRpc,
    requestControlTakeover,
  };
}
