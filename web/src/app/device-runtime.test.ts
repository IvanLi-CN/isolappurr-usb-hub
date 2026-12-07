import { describe, expect, test } from "bun:test";

import { createDemoDesktopAgent } from "../domain/desktopAgent";
import { LocalUsbAgentHttpError } from "../domain/hardwareConsole";
import { ensureDemoFetchInterceptor, resetDemoModeSession } from "./demo-mode";
import {
  jsonlTimeoutMsForMethod,
  runQueuedDeviceRequest,
} from "./device-runtime-jsonl";
import {
  localUsbErrorToDeviceApiError,
  resetLocalUsbRuntimeState,
  shouldResetLocalUsbConnectionCache,
  shouldReuseLocalUsbAgentForDemoMode,
} from "./device-runtime-local-usb";
import {
  httpRequestBaseUrlForDevice,
  isDevicePollCurrent,
  isRuntimeIdentityVerifiedForBinding,
  isRuntimeIdentityVerifiedForTransport,
  resetDeviceRuntimeConnectionState,
  resolvePolledActiveEndpoint,
  runtimeMutationIdentityError,
  shortApiError,
  takePendingDevicePollBaseUrl,
} from "./device-runtime-support";
import {
  orderedDeviceTransports,
  resolveActiveDeviceTransport,
  resolveTransportBadgeState,
} from "./device-runtime-transport-selection";
import { shouldForgetWebSerialTransport } from "./device-runtime-web-serial";

function mockDemoSessionStorage() {
  const store = new Map<string, string>();
  Object.defineProperty(globalThis, "window", {
    configurable: true,
    value: {
      location: { origin: "http://127.0.0.1:45173" },
      sessionStorage: {
        getItem: (key: string) => store.get(key) ?? null,
        setItem: (key: string, value: string) => void store.set(key, value),
        removeItem: (key: string) => void store.delete(key),
      },
      dispatchEvent: () => true,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
      setInterval,
      clearInterval,
      setTimeout,
      clearTimeout,
    },
  });
}

describe("localUsbErrorToDeviceApiError", () => {
  test("preserves structured devd busy errors", () => {
    const error = localUsbErrorToDeviceApiError(
      new LocalUsbAgentHttpError("device busy", 409, "busy", true),
    );

    expect(error).toEqual({
      kind: "busy",
      message: "device busy",
      retryable: true,
    });
  });

  test("preserves structured devd API errors instead of marking offline", () => {
    const error = localUsbErrorToDeviceApiError(
      new LocalUsbAgentHttpError(
        "connected device firmware version `0.0.1` is incompatible",
        400,
        "bad_request",
        false,
      ),
    );

    expect(error).toEqual({
      kind: "api_error",
      status: 400,
      code: "bad_request",
      message: "connected device firmware version `0.0.1` is incompatible",
      retryable: false,
    });
  });
});

describe("runtimeMutationIdentityError", () => {
  test("blocks mutations until the canonical device identity is confirmed", () => {
    expect(runtimeMutationIdentityError("port.power_set", false)).toEqual({
      kind: "invalid_response",
      message: "device identity is not confirmed",
    });
    expect(runtimeMutationIdentityError("port.power_set", true)).toBeNull();
    expect(runtimeMutationIdentityError("ports.get", false)).toBeNull();
  });
});

describe("isRuntimeIdentityVerifiedForTransport", () => {
  const httpRuntime = {
    identityVerified: true,
    transport: "http" as const,
    activeEndpoint: { kind: "http" as const, url: "http://hub.local" },
  };

  test("requires identity verification for the exact active transport", () => {
    expect(isRuntimeIdentityVerifiedForTransport(httpRuntime, "http")).toBe(
      true,
    );
    expect(
      isRuntimeIdentityVerifiedForTransport(httpRuntime, "web_serial"),
    ).toBe(false);
    expect(
      isRuntimeIdentityVerifiedForTransport(
        { ...httpRuntime, activeEndpoint: null },
        "http",
      ),
    ).toBe(false);
  });
});

describe("isRuntimeIdentityVerifiedForBinding", () => {
  test("binds HTTP mutations to the verified active URL, not the saved URL", () => {
    const activeUrl = "http://192.168.31.224";
    const savedUrl = "http://hub.local";
    const endpoint = { kind: "http" as const, url: activeUrl };
    const runtime = {
      identityVerified: true,
      transport: "http" as const,
      activeEndpoint: endpoint,
    };
    const confirmedBinding = {
      transport: "http" as const,
      binding: activeUrl,
      endpoint,
    };

    expect(
      isRuntimeIdentityVerifiedForBinding(
        runtime,
        "http",
        confirmedBinding,
        activeUrl,
      ),
    ).toBe(true);
    expect(
      isRuntimeIdentityVerifiedForBinding(
        runtime,
        "http",
        confirmedBinding,
        savedUrl,
      ),
    ).toBe(false);
  });

  test("requires the same Web Serial transport object as the identity poll", () => {
    const confirmedPort = {};
    const replacementPort = {};
    const runtime = {
      identityVerified: true,
      transport: "web_serial" as const,
      activeEndpoint: {
        kind: "web_serial" as const,
        usbVendorId: 0x303a,
        usbProductId: 0x1001,
      },
    };
    const confirmedBinding = {
      transport: "web_serial" as const,
      binding: confirmedPort,
      endpoint: runtime.activeEndpoint,
    };

    expect(
      isRuntimeIdentityVerifiedForBinding(
        runtime,
        "web_serial",
        confirmedBinding,
        confirmedPort,
      ),
    ).toBe(true);
    expect(
      isRuntimeIdentityVerifiedForBinding(
        runtime,
        "web_serial",
        confirmedBinding,
        replacementPort,
      ),
    ).toBe(false);
  });
});

describe("shouldResetLocalUsbConnectionCache", () => {
  test("keeps cached agent and device links for structured devd errors", () => {
    expect(
      shouldResetLocalUsbConnectionCache(
        new LocalUsbAgentHttpError("device busy", 409, "busy", true),
      ),
    ).toBe(false);
  });

  test("resets cache for transport-level failures", () => {
    expect(shouldResetLocalUsbConnectionCache(new Error("fetch failed"))).toBe(
      true,
    );
  });
});

describe("shouldReuseLocalUsbAgentForDemoMode", () => {
  test("rejects a cached demo agent after demo mode exits", () => {
    expect(
      shouldReuseLocalUsbAgentForDemoMode(createDemoDesktopAgent(), false),
    ).toBe(false);
  });

  test("rejects a cached real agent when demo mode is enabled", () => {
    expect(
      shouldReuseLocalUsbAgentForDemoMode(
        {
          token: "real-token",
          agentBaseUrl: "http://127.0.0.1:51200",
        },
        true,
      ),
    ).toBe(false);
  });
});

describe("resolvePolledActiveEndpoint", () => {
  const httpEndpoint = {
    kind: "http" as const,
    url: "http://192.168.31.224",
  };

  test("accepts the actual HTTP URL only after a matching identity poll", () => {
    expect(
      resolvePolledActiveEndpoint({
        currentGeneration: true,
        identityVerified: true,
        transportLocked: false,
        portsBinding: "http://192.168.31.224",
        infoBinding: "http://192.168.31.224",
        portsEndpoint: httpEndpoint,
        infoEndpoint: httpEndpoint,
      }),
    ).toEqual(httpEndpoint);
  });

  test("accepts the actual Local USB path without using an HTTP address", () => {
    const endpoint = {
      kind: "local_usb" as const,
      portPath: "/dev/cu.usbmodem21231401",
    };
    expect(
      resolvePolledActiveEndpoint({
        currentGeneration: true,
        identityVerified: true,
        transportLocked: false,
        portsBinding: "port:/dev/cu.usbmodem21231401",
        infoBinding: "port:/dev/cu.usbmodem21231401",
        portsEndpoint: endpoint,
        infoEndpoint: endpoint,
      }),
    ).toEqual(endpoint);
  });

  test("accepts Web Serial metadata from one held transport object", () => {
    const transport = {};
    const endpoint = {
      kind: "web_serial" as const,
      usbVendorId: 0x303a,
      usbProductId: 0x1001,
    };
    expect(
      resolvePolledActiveEndpoint({
        currentGeneration: true,
        identityVerified: true,
        transportLocked: false,
        portsBinding: transport,
        infoBinding: transport,
        portsEndpoint: endpoint,
        infoEndpoint: endpoint,
      }),
    ).toEqual(endpoint);
  });

  test("rejects delayed, switched-target, unverified, and exclusive results", () => {
    const valid = {
      currentGeneration: true,
      identityVerified: true,
      transportLocked: false,
      portsBinding: "http://192.168.31.224",
      infoBinding: "http://192.168.31.224",
      portsEndpoint: httpEndpoint,
      infoEndpoint: httpEndpoint,
    };
    expect(
      resolvePolledActiveEndpoint({ ...valid, currentGeneration: false }),
    ).toBeNull();
    expect(
      resolvePolledActiveEndpoint({
        ...valid,
        infoBinding: "http://192.168.31.225",
      }),
    ).toBeNull();
    expect(
      resolvePolledActiveEndpoint({ ...valid, identityVerified: false }),
    ).toBeNull();
    expect(
      resolvePolledActiveEndpoint({ ...valid, transportLocked: true }),
    ).toBeNull();
  });
});

describe("runtime poll ownership helpers", () => {
  test("commits only current leader poll results", () => {
    expect(isDevicePollCurrent(true, 4, 4)).toBe(true);
    expect(isDevicePollCurrent(false, 4, 4)).toBe(false);
    expect(isDevicePollCurrent(true, 4, 5)).toBe(false);
  });

  test("retries the newest queued poll URL before a stale request URL", () => {
    const pending = { d1: "http://192.168.31.224" };
    expect(
      takePendingDevicePollBaseUrl(pending, "d1", "http://hub.local"),
    ).toBe("http://192.168.31.224");
    expect(pending).toEqual({});
    expect(takePendingDevicePollBaseUrl(pending, "d1", null)).toBeNull();
  });

  test("uses the verified active HTTP URL for later requests", () => {
    const device = {
      id: "aabbcc001122",
      name: "Hub",
      baseUrl: "http://hub.local",
    };
    const runtime = {
      identityVerified: true,
      transport: "http" as const,
      activeEndpoint: {
        kind: "http" as const,
        url: "http://192.168.31.224",
      },
    };
    expect(httpRequestBaseUrlForDevice(device, runtime)).toBe(
      "http://192.168.31.224",
    );
    expect(
      httpRequestBaseUrlForDevice(device, {
        ...runtime,
        identityVerified: false,
      }),
    ).toBe("http://hub.local");
  });

  test("drops connection authority when this tab loses the leader lease", () => {
    const runtime = {
      lastOkAt: 100,
      lastError: null,
      transport: "http" as const,
      activeEndpoint: { kind: "http" as const, url: "http://hub.local" },
      identityVerified: true,
      channels: {
        http: { lastOkAt: 100, lastError: null },
        web_serial: { lastOkAt: null, lastError: null },
        local_usb: { lastOkAt: null, lastError: null },
      },
      hub: null,
      ports: null,
      pending: { port_a: false, port_c: false },
      powerConfig: null,
      idleBias: null,
      pdDiagnostics: null,
      revision: 0,
      command: null,
    };
    expect(resetDeviceRuntimeConnectionState({ d1: runtime }).d1).toMatchObject(
      {
        lastOkAt: null,
        transport: null,
        activeEndpoint: null,
        identityVerified: false,
        channels: {
          http: { lastOkAt: null, lastError: null },
        },
      },
    );
  });
});

describe("resetLocalUsbRuntimeState", () => {
  test("clears local usb transport state after a mode switch", () => {
    expect(
      resetLocalUsbRuntimeState({
        d1: {
          lastOkAt: 1,
          lastError: null,
          transport: "local_usb",
          activeEndpoint: {
            kind: "local_usb",
            portPath: "/dev/cu.usbmodem21221401",
          },
          identityVerified: true,
          channels: {
            http: { lastOkAt: 2, lastError: null },
            web_serial: { lastOkAt: 3, lastError: null },
            local_usb: {
              lastOkAt: 4,
              lastError: { kind: "offline", message: "demo agent offline" },
            },
          },
          hub: null,
          ports: null,
          pending: { port_a: false, port_c: false },
        },
      }),
    ).toEqual({
      d1: {
        lastOkAt: 1,
        lastError: null,
        transport: null,
        activeEndpoint: null,
        identityVerified: true,
        channels: {
          http: { lastOkAt: 2, lastError: null },
          web_serial: { lastOkAt: 3, lastError: null },
          local_usb: { lastOkAt: null, lastError: null },
        },
        hub: null,
        ports: null,
        pending: { port_a: false, port_c: false },
      },
    });
  });
});

describe("orderedDeviceTransports", () => {
  test("drops stale web serial preference after the browser transport is gone", () => {
    expect(
      orderedDeviceTransports({
        preferred: "web_serial",
        runtimeTransport: "local_usb",
        channelLastOkAt: {
          http: null,
          web_serial: Date.now(),
          local_usb: Date.now(),
        },
        httpLinked: true,
        localUsbLinked: true,
        webSerialLinked: false,
        preferLocalUsbFirst: true,
      }),
    ).toEqual(["local_usb", "http"]);
  });

  test("keeps an active web serial transport first while it is still linked", () => {
    expect(
      orderedDeviceTransports({
        preferred: "web_serial",
        runtimeTransport: "http",
        channelLastOkAt: {
          http: Date.now(),
          web_serial: Date.now(),
          local_usb: Date.now(),
        },
        httpLinked: true,
        localUsbLinked: true,
        webSerialLinked: true,
        preferLocalUsbFirst: false,
      }),
    ).toEqual(["web_serial", "http", "local_usb"]);
  });
});

describe("shouldForgetWebSerialTransport", () => {
  test("keeps the browser transport after a transient JSONL timeout", () => {
    expect(
      shouldForgetWebSerialTransport(
        new Error(
          "No IsolaPurr JSONL response received from this serial device.",
        ),
      ),
    ).toBe(false);
  });

  test("forgets the browser transport after a hard disconnect", () => {
    expect(
      shouldForgetWebSerialTransport(
        new Error("Web Serial transport disconnected"),
      ),
    ).toBe(true);
    expect(
      shouldForgetWebSerialTransport(
        new Error("Serial stream closed before a JSONL response"),
      ),
    ).toBe(true);
  });
});

describe("resolveActiveDeviceTransport", () => {
  const devices = [
    {
      id: "856a141cdbd4",
      name: "isolapurr-usb-hub-856a141cdbd4",
      baseUrl: "http://isolapurr-usb-hub-856a141cdbd4.local",
      transports: {
        httpBaseUrl: "http://isolapurr-usb-hub-856a141cdbd4.local",
      },
    },
  ];

  test("keeps web serial active while the live link still exists", () => {
    expect(
      resolveActiveDeviceTransport({
        deviceId: "856a141cdbd4",
        devices,
        runtime: {
          lastOkAt: Date.now(),
          lastError: null,
          transport: "web_serial",
          activeEndpoint: null,
          identityVerified: false,
          channels: {
            http: { lastOkAt: Date.now(), lastError: null },
            web_serial: { lastOkAt: Date.now(), lastError: null },
            local_usb: { lastOkAt: null, lastError: null },
          },
          hub: null,
          ports: null,
          pending: { port_a: false, port_c: false },
        },
        preferred: "web_serial",
        localUsbPortPath: null,
        hasLocalUsbLink: false,
        hasWebSerialLink: true,
      }),
    ).toBe("web_serial");
  });

  test("drops stale web serial and falls back to LAN when the link is gone", () => {
    expect(
      resolveActiveDeviceTransport({
        deviceId: "856a141cdbd4",
        devices,
        runtime: {
          lastOkAt: Date.now(),
          lastError: {
            kind: "offline",
            message: "Web Serial transport disconnected",
          },
          transport: "web_serial",
          activeEndpoint: null,
          identityVerified: false,
          channels: {
            http: { lastOkAt: Date.now(), lastError: null },
            web_serial: {
              lastOkAt: Date.now(),
              lastError: {
                kind: "offline",
                message: "Web Serial transport disconnected",
              },
            },
            local_usb: { lastOkAt: null, lastError: null },
          },
          hub: null,
          ports: null,
          pending: { port_a: false, port_c: false },
        },
        preferred: "web_serial",
        localUsbPortPath: null,
        hasLocalUsbLink: false,
        hasWebSerialLink: false,
      }),
    ).toBe("http");
  });
});

describe("resolveTransportBadgeState", () => {
  test("shows a linked online serial channel as connected", () => {
    expect(
      resolveTransportBadgeState({
        candidate: "web_serial",
        activeTransport: "http",
        channelOnline: true,
        linked: true,
        hasHistory: true,
      }),
    ).toBe("connected");
  });

  test("downgrades serial to history when only historical state remains", () => {
    expect(
      resolveTransportBadgeState({
        candidate: "web_serial",
        activeTransport: "http",
        channelOnline: false,
        linked: false,
        hasHistory: true,
      }),
    ).toBe("history");
  });

  test("keeps persisted serial history visible without a live link", () => {
    expect(
      resolveTransportBadgeState({
        candidate: "web_serial",
        activeTransport: "http",
        channelOnline: false,
        linked: false,
        hasHistory: true,
      }),
    ).toBe("history");
  });
});

describe("jsonlTimeoutMsForMethod", () => {
  test("uses the long idle-bias timeout for calibration runs", () => {
    expect(jsonlTimeoutMsForMethod("power.idle_bias_run")).toBe(178_000);
  });

  test("keeps wifi-clear-like requests on the shorter recovery timeout", () => {
    expect(jsonlTimeoutMsForMethod("wifi.clear")).toBe(8_000);
    expect(jsonlTimeoutMsForMethod("settings.reset", { scope: "wifi" })).toBe(
      8_000,
    );
  });

  test("leaves ordinary requests on the default transport timeout", () => {
    expect(jsonlTimeoutMsForMethod("power.config_get")).toBeUndefined();
  });
});

describe("runQueuedDeviceRequest", () => {
  test("serializes requests for the same device", async () => {
    const queues: Record<string, Promise<void>> = {};
    const events: string[] = [];
    let releaseFirst: (() => void) | null = null;
    let notifyFirstStarted: (() => void) | null = null;
    const firstStarted = new Promise<void>((resolve) => {
      notifyFirstStarted = resolve;
    });

    const first = runQueuedDeviceRequest(queues, "f293cc9c139e", async () => {
      events.push("first:start");
      notifyFirstStarted?.();
      await new Promise<void>((resolve) => {
        releaseFirst = resolve;
      });
      events.push("first:end");
      return "first";
    });

    const second = runQueuedDeviceRequest(queues, "f293cc9c139e", async () => {
      events.push("second:start");
      events.push("second:end");
      return "second";
    });

    await firstStarted;
    expect(events).toEqual(["first:start"]);

    releaseFirst?.();
    const results = await Promise.all([first, second]);
    expect(results).toEqual(["first", "second"]);
    expect(events).toEqual([
      "first:start",
      "first:end",
      "second:start",
      "second:end",
    ]);
  });

  test("keeps different devices independent", async () => {
    const queues: Record<string, Promise<void>> = {};
    const events: string[] = [];

    await Promise.all([
      runQueuedDeviceRequest(queues, "f293cc9c139e", async () => {
        events.push("f293:start");
        await Promise.resolve();
        events.push("f293:end");
      }),
      runQueuedDeviceRequest(queues, "856a141cdbd4", async () => {
        events.push("856a:start");
        await Promise.resolve();
        events.push("856a:end");
      }),
    ]);

    expect(events).toContain("f293:start");
    expect(events).toContain("856a:start");
    expect(events).toContain("f293:end");
    expect(events).toContain("856a:end");
  });
});

describe("demo local usb runtime power", () => {
  test("routes runtime power toggles through the demo local-usb device endpoint", async () => {
    mockDemoSessionStorage();
    const originalFetch = globalThis.fetch;
    ensureDemoFetchInterceptor();
    resetDemoModeSession();

    const response = await fetch(
      "https://demo-agent.invalid/api/v1/devices/ddeecc003344/power/runtime?owner=7",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "output", enabled: false }),
      },
    );

    const json = (await response.json()) as {
      response?: { runtime?: { output_enabled?: boolean } };
    };
    expect(response.ok).toBe(true);
    expect(json.response?.runtime?.output_enabled).toBe(false);

    globalThis.fetch = originalFetch;
  });
});

describe("shortApiError", () => {
  test("maps browser-blocked and name-resolution failures to actionable labels", () => {
    expect(
      shortApiError({
        kind: "browser_blocked",
        actionable: "Browser blocked",
        message: "blocked",
      }),
    ).toBe("Browser blocked: private-network access");
    expect(
      shortApiError({
        kind: "name_resolution",
        actionable: "Name/Reachability",
        message: "not resolved",
      }),
    ).toBe("Name/Reachability: use verified IPv4");
  });
});
