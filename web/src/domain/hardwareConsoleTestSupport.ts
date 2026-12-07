const originalFetch = globalThis.fetch;
const originalNavigator = globalThis.navigator;

export function resetGlobalFetch() {
  globalThis.fetch = originalFetch;
}

export function restoreNavigator() {
  if (originalNavigator) {
    Object.defineProperty(globalThis, "navigator", {
      value: originalNavigator,
      configurable: true,
      writable: true,
    });
  }
}
