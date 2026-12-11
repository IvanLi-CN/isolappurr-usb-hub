import { afterEach, describe, expect, mock, test } from "bun:test";
import {
  forgetGrantedWebSerialPort,
  getReusableGrantedWebSerialPort,
  parseWebSerialJsonLine,
  probeWebSerialBoard,
  refreshGrantedWebSerialPort,
  requestWebSerialPort,
  WebSerialJsonlTransport,
} from "./hardwareConsole";
import {
  resetGlobalFetch,
  restoreNavigator,
} from "./hardwareConsoleTestSupport";

afterEach(() => {
  resetGlobalFetch();
  mock.restore();
  restoreNavigator();
});

describe("parseWebSerialJsonLine", () => {
  test("parses a clean JSONL response line", () => {
    expect(parseWebSerialJsonLine('{"id":1,"ok":true}')).toEqual({
      id: 1,
      ok: true,
    });
  });

  test("salvages a JSON payload after serial noise", () => {
    expect(parseWebSerialJsonLine('boot:ok {"id":7,"result":"ready"}')).toEqual(
      {
        id: 7,
        result: "ready",
      },
    );
  });

  test("ignores non-JSON boot chatter", () => {
    expect(parseWebSerialJsonLine("rst:0x1 (POWERON),boot:0x8")).toBeNull();
  });
});

describe("WebSerialJsonlTransport probe deadlines", () => {
  test("closes a port whose open call outlives the probe deadline", async () => {
    let closeCalls = 0;
    const port = {
      readable: null,
      writable: null,
      open: () => new Promise<void>(() => undefined),
      close: async () => {
        closeCalls += 1;
      },
    };
    const transport = new WebSerialJsonlTransport();
    const startedAt = performance.now();

    await expect(
      transport.connectToPort(port as never, {
        deadlineAt: Date.now() + 50,
      }),
    ).rejects.toThrow("probe timed out");

    expect(performance.now() - startedAt).toBeLessThan(250);
    expect(closeCalls).toBe(1);
  });

  test("closes a port that finishes opening after the probe deadline", async () => {
    let finishOpen: (() => void) | null = null;
    let opened = false;
    let closeCalls = 0;
    let resolveLateClose: (() => void) | null = null;
    const lateClose = new Promise<void>((resolve) => {
      resolveLateClose = resolve;
    });
    const port = {
      readable: null,
      writable: null,
      open: () =>
        new Promise<void>((resolve) => {
          finishOpen = () => {
            opened = true;
            resolve();
          };
        }),
      close: async () => {
        closeCalls += 1;
        if (!opened) {
          throw new Error("Port is still opening");
        }
        opened = false;
        resolveLateClose?.();
      },
    };
    const transport = new WebSerialJsonlTransport();

    await expect(
      transport.connectToPort(port as never, {
        deadlineAt: Date.now() + 50,
      }),
    ).rejects.toThrow("probe timed out");
    expect(closeCalls).toBe(1);

    finishOpen?.();
    // Await the cleanup signal the fake port already exposes. Racing a fixed
    // sleep only guesses how long `open()` takes to settle on a loaded runner.
    await lateClose;

    expect(closeCalls).toBe(2);
    expect(opened).toBe(false);
  }, 8000);

  test("aborts a pending firmware request and ignores a late frame", async () => {
    let controller: ReadableStreamDefaultController<Uint8Array> | null = null;
    const port = {
      readable: null as ReadableStream<Uint8Array> | null,
      writable: null as WritableStream<Uint8Array> | null,
      open: async () => {
        port.readable = new ReadableStream<Uint8Array>({
          start(value) {
            controller = value;
          },
        });
        port.writable = new WritableStream<Uint8Array>();
      },
      close: async () => undefined,
    };
    const abort = new AbortController();
    const transport = new WebSerialJsonlTransport();
    await transport.connectToPort(port as never);
    const request = transport.request(
      { id: 7, method: "info", timeoutMs: 5_000 },
      { signal: abort.signal, deadlineAt: Date.now() + 5_000 },
    );

    abort.abort(new Error("Probe timed out."));
    await expect(request).rejects.toThrow("Probe timed out.");
    expect(() => {
      controller?.enqueue(new TextEncoder().encode('{"id":7,"result":{}}\n'));
    }).not.toThrow();
    await transport.disconnect();
  });
});

describe("refreshGrantedWebSerialPort", () => {
  test("prefers the single granted port after probe reconnect", async () => {
    const stalePort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    const freshPort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };

    Object.defineProperty(globalThis, "navigator", {
      value: {
        serial: {
          getPorts: async () => [freshPort],
        },
      },
      configurable: true,
      writable: true,
    });

    await expect(refreshGrantedWebSerialPort(stalePort as never)).resolves.toBe(
      freshPort,
    );
  });

  test(
    "fails when multiple granted ports remain ambiguous",
    { timeout: 8_000 },
    async () => {
      const stalePort = {
        readable: null,
        writable: null,
        close: async () => undefined,
        open: async () => undefined,
        getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
      };
      const portA = {
        readable: null,
        writable: null,
        close: async () => undefined,
        open: async () => undefined,
        getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
      };
      const portB = {
        readable: null,
        writable: null,
        close: async () => undefined,
        open: async () => undefined,
        getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
      };

      Object.defineProperty(globalThis, "navigator", {
        value: {
          serial: {
            getPorts: async () => [portA, portB],
          },
        },
        configurable: true,
        writable: true,
      });

      await expect(
        refreshGrantedWebSerialPort(stalePort as never),
      ).rejects.toThrow(
        "Browser granted Web USB ports are ambiguous or unavailable.",
      );
    },
  );

  test("waits for a re-enumerated port object instead of reusing the stale handle immediately", async () => {
    const stalePort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    const freshPort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    let attempts = 0;

    Object.defineProperty(globalThis, "navigator", {
      value: {
        serial: {
          getPorts: async () => {
            attempts += 1;
            return attempts < 3 ? [stalePort] : [freshPort];
          },
        },
      },
      configurable: true,
      writable: true,
    });

    await expect(refreshGrantedWebSerialPort(stalePort as never)).resolves.toBe(
      freshPort,
    );
    expect(attempts).toBeGreaterThanOrEqual(3);
  });

  test("stops re-enumeration polling at the probe deadline", async () => {
    const stalePort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };

    Object.defineProperty(globalThis, "navigator", {
      value: {
        serial: {
          getPorts: async () => [stalePort],
        },
      },
      configurable: true,
      writable: true,
    });

    const startedAt = performance.now();
    await expect(
      refreshGrantedWebSerialPort(stalePort as never, {
        deadlineAt: Date.now() + 60,
      }),
    ).rejects.toThrow("probe timed out");
    expect(performance.now() - startedAt).toBeLessThan(250);
  });
});

describe("forgetGrantedWebSerialPort", () => {
  test("forgets the refreshed granted port when browser revoke is supported", async () => {
    const stalePort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    const calls: string[] = [];
    const freshPort = {
      readable: null,
      writable: null,
      close: async () => {
        calls.push("close");
      },
      forget: async () => {
        calls.push("forget");
      },
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };

    Object.defineProperty(globalThis, "navigator", {
      value: {
        serial: {
          getPorts: async () => [freshPort],
        },
      },
      configurable: true,
      writable: true,
    });

    await expect(forgetGrantedWebSerialPort(stalePort as never)).resolves.toBe(
      true,
    );
    expect(calls).toEqual(["close", "forget"]);
  });

  test("returns false when browser revoke is unavailable", async () => {
    const port = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };

    Object.defineProperty(globalThis, "navigator", {
      value: {
        serial: {
          getPorts: async () => [port],
        },
      },
      configurable: true,
      writable: true,
    });

    await expect(forgetGrantedWebSerialPort(port as never)).resolves.toBe(
      false,
    );
  });
});

describe("requestWebSerialPort", () => {
  test("reuses the preferred granted port when multiple browser ports are already authorized", async () => {
    const preferredPort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    const otherPort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x1a86, usbProductId: 0x7523 }),
    };
    const requestPort = mock(async () => {
      throw new Error("chooser should not open");
    });

    Object.defineProperty(globalThis, "navigator", {
      value: {
        serial: {
          getPorts: async () => [otherPort, preferredPort],
          requestPort,
        },
      },
      configurable: true,
      writable: true,
    });

    await expect(
      getReusableGrantedWebSerialPort(preferredPort as never),
    ).resolves.toBe(preferredPort);
    await expect(requestWebSerialPort(preferredPort as never)).resolves.toBe(
      preferredPort,
    );
    expect(requestPort).not.toHaveBeenCalled();
  });

  test("reuses the single granted browser port before opening the chooser", async () => {
    const grantedPort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    const requestPort = mock(async () => {
      throw new Error("chooser should not open");
    });

    Object.defineProperty(globalThis, "navigator", {
      value: {
        serial: {
          getPorts: async () => [grantedPort],
          requestPort,
        },
      },
      configurable: true,
      writable: true,
    });

    await expect(requestWebSerialPort()).resolves.toBe(grantedPort);
    expect(requestPort).not.toHaveBeenCalled();
  });

  test("falls back to the chooser when granted ports are ambiguous", async () => {
    const portA = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    const portB = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    const chosenPort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };
    const requestPort = mock(async () => chosenPort);

    Object.defineProperty(globalThis, "navigator", {
      value: {
        serial: {
          getPorts: async () => [portA, portB],
          requestPort,
        },
      },
      configurable: true,
      writable: true,
    });

    await expect(requestWebSerialPort()).resolves.toBe(chosenPort);
    expect(requestPort).toHaveBeenCalledTimes(1);
  });
});

describe("probeWebSerialBoard", () => {
  test("disconnects the esptool transport before returning the granted port to later flash steps", async () => {
    const cleanupCalls = {
      disconnect: 0,
      portClose: 0,
      loaderAfter: 0,
      detectChip: 0,
      loaderMain: 0,
      setDTR: 0,
      setRTS: 0,
      tracingEnabled: null as boolean | null,
    };
    const fakePort = {
      readable: null,
      writable: null,
      close: async () => {
        cleanupCalls.portClose += 1;
      },
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };

    class FakeTransport {
      constructor(
        readonly device: typeof fakePort,
        readonly _enableTracing: boolean,
      ) {
        cleanupCalls.tracingEnabled = _enableTracing;
      }

      async disconnect() {
        cleanupCalls.disconnect += 1;
      }

      async setDTR(_value: boolean) {
        cleanupCalls.setDTR += 1;
      }

      async setRTS(_value: boolean) {
        cleanupCalls.setRTS += 1;
      }
    }

    class FakeLoader {
      readonly chip = {
        getChipDescription: async () => "ESP32-S3 (revision v0.2)",
        getChipFeatures: async () => ["Wi-Fi", "BLE"],
        readMac: async () => "9c:13:9e:f2:93:cc",
        getCrystalFreq: async () => 40,
        postConnect: async () => undefined,
      };
      readonly ESP_MEM_END = 0;

      constructor(readonly _options: unknown) {}

      _appendArray(left: Uint8Array, right: Uint8Array) {
        return new Uint8Array([...left, ...right]);
      }

      _intToByteArray(value: number) {
        return new Uint8Array([value & 0xff, (value >> 8) & 0xff]);
      }

      async checkCommand() {
        return undefined;
      }

      async memFinish() {
        return undefined;
      }

      async detectChip() {
        cleanupCalls.detectChip += 1;
        return "ESP32-S3";
      }

      async main() {
        cleanupCalls.loaderMain += 1;
        throw new Error("Full esptool initialization must not run for probe.");
      }

      async detectFlashSize() {
        return "4MB";
      }

      async after() {
        cleanupCalls.loaderAfter += 1;
      }
    }

    mock.module("esptool-js", () => ({
      ESPLoader: FakeLoader,
      Transport: FakeTransport,
    }));

    const board = await probeWebSerialBoard(fakePort as never);

    expect(board.mcuModel).toBe("ESP32-S3");
    expect(cleanupCalls.detectChip).toBe(1);
    expect(cleanupCalls.loaderMain).toBe(0);
    expect(cleanupCalls.tracingEnabled).toBe(false);
    expect(cleanupCalls.loaderAfter).toBe(1);
    expect(cleanupCalls.setDTR).toBeGreaterThan(0);
    expect(cleanupCalls.setRTS).toBeGreaterThan(0);
    expect(cleanupCalls.disconnect).toBe(1);
    expect(cleanupCalls.portClose).toBe(0);
  });

  test("does not reset the board after a low-level probe is cancelled", async () => {
    const cleanupCalls = {
      disconnect: 0,
      loaderAfter: 0,
      setDTR: 0,
      setRTS: 0,
    };
    const fakePort = {
      readable: null,
      writable: null,
      close: async () => undefined,
      open: async () => undefined,
      getInfo: () => ({ usbVendorId: 0x303a, usbProductId: 0x1001 }),
    };

    class HangingTransport {
      constructor(
        readonly device: typeof fakePort,
        readonly _enableTracing: boolean,
      ) {}

      async disconnect() {
        cleanupCalls.disconnect += 1;
      }

      async setDTR(_value: boolean) {
        cleanupCalls.setDTR += 1;
      }

      async setRTS(_value: boolean) {
        cleanupCalls.setRTS += 1;
      }
    }

    class HangingLoader {
      readonly chip = {};

      constructor(readonly _options: unknown) {}

      async detectChip() {
        return await new Promise<void>(() => undefined);
      }

      async after() {
        cleanupCalls.loaderAfter += 1;
      }
    }

    mock.module("esptool-js", () => ({
      ESPLoader: HangingLoader,
      Transport: HangingTransport,
    }));

    const controller = new AbortController();
    const probe = probeWebSerialBoard(fakePort as never, {
      signal: controller.signal,
    });
    setTimeout(
      () => controller.abort(new Error("Web Serial probe timed out.")),
      20,
    );

    await expect(probe).rejects.toThrow("probe timed out");
    expect(cleanupCalls.loaderAfter).toBe(0);
    expect(cleanupCalls.setDTR).toBe(0);
    expect(cleanupCalls.setRTS).toBe(0);
    expect(cleanupCalls.disconnect).toBeGreaterThan(0);
  });
});
