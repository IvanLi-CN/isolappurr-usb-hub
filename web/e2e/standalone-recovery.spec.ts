import { expect, type Page, test } from "@playwright/test";

const STANDALONE_MEDIA_QUERIES = [
  "(display-mode: standalone)",
  "(display-mode: window-controls-overlay)",
  "(display-mode: fullscreen)",
];

async function forceStandaloneLaunchShell(page: Page) {
  await page.addInitScript(
    ({ standaloneMediaQueries }) => {
      const createMediaQueryList = (query: string, matches: boolean) => ({
        matches,
        media: query,
        onchange: null,
        addEventListener() {},
        removeEventListener() {},
        addListener() {},
        removeListener() {},
        dispatchEvent() {
          return false;
        },
      });

      const originalMatchMedia = window.matchMedia.bind(window);
      window.matchMedia = (query: string) => {
        if (standaloneMediaQueries.includes(query)) {
          return createMediaQueryList(
            query,
            query === standaloneMediaQueries[0],
          );
        }
        return originalMatchMedia(query);
      };
    },
    { standaloneMediaQueries: STANDALONE_MEDIA_QUERIES },
  );
}

async function stubServiceWorkerForBootRecovery(
  page: Page,
  mode: "none" | "waiting" | "updates-to-waiting",
) {
  await page.addInitScript(
    ({ recoveryMode }) => {
      const listeners = new Set<(event: Event) => void>();
      const registrationListeners = new Set<(event: Event) => void>();
      const workerListeners = new Set<(event: Event) => void>();

      const waitingWorker = {
        postMessage(message: { type?: string }) {
          if (message?.type !== "SKIP_WAITING") {
            return;
          }
          setTimeout(() => {
            for (const listener of listeners) {
              listener(new Event("controllerchange"));
            }
          }, 0);
        },
      };

      const registration = {
        installing: null as null | EventTarget,
        waiting: recoveryMode === "waiting" ? waitingWorker : null,
        addEventListener(type: string, listener: (event: Event) => void) {
          if (type === "updatefound") {
            registrationListeners.add(listener);
          }
        },
        removeEventListener(type: string, listener: (event: Event) => void) {
          if (type === "updatefound") {
            registrationListeners.delete(listener);
          }
        },
        async update() {
          if (recoveryMode !== "updates-to-waiting" || registration.waiting) {
            return;
          }

          const installing = new EventTarget();
          Object.defineProperty(installing, "state", {
            configurable: true,
            get: () => (registration.waiting ? "installed" : "installing"),
          });
          const originalAddEventListener =
            installing.addEventListener.bind(installing);
          installing.addEventListener = (type, listener, options) => {
            if (type === "statechange") {
              workerListeners.add(listener as (event: Event) => void);
            }
            originalAddEventListener(type, listener, options);
          };
          const originalRemoveEventListener =
            installing.removeEventListener.bind(installing);
          installing.removeEventListener = (type, listener, options) => {
            if (type === "statechange") {
              workerListeners.delete(listener as (event: Event) => void);
            }
            originalRemoveEventListener(type, listener, options);
          };

          registration.installing = installing;
          for (const listener of registrationListeners) {
            listener(new Event("updatefound"));
          }

          setTimeout(() => {
            registration.waiting = waitingWorker;
            for (const listener of workerListeners) {
              listener(new Event("statechange"));
            }
          }, 0);
        },
      };

      const serviceWorker = {
        controller: null,
        ready: Promise.resolve(undefined),
        addEventListener(type: string, listener: (event: Event) => void) {
          if (type === "controllerchange") {
            listeners.add(listener);
          }
        },
        removeEventListener(type: string, listener: (event: Event) => void) {
          if (type === "controllerchange") {
            listeners.delete(listener);
          }
        },
        async getRegistration() {
          if (recoveryMode === "none") {
            return null;
          }

          return registration;
        },
        async getRegistrations() {
          return recoveryMode === "none" ? [] : [registration];
        },
        async register() {
          return {
            active: null,
            addEventListener() {},
            installing: null,
            scope: "/",
            update: async () => {},
            waiting: null,
          };
        },
      };

      Object.defineProperty(navigator, "serviceWorker", {
        configurable: true,
        value: serviceWorker,
      });
    },
    { recoveryMode: mode },
  );
}

test("shows the standalone startup shell before the app mounts", async ({
  page,
}) => {
  await forceStandaloneLaunchShell(page);

  await page.route(/\/assets\/index-[^/]+\.js$/, async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 1200));
    await route.continue();
  });

  const navigation = page.goto("/");

  await expect(page.getByTestId("pwa-startup-shell")).toBeVisible();
  await expect(page.getByTestId("pwa-startup-shell-status")).toHaveText(
    "Starting console…",
  );

  await navigation;
  await expect(page.getByTestId("dashboard")).toBeVisible();
  await expect(page.getByTestId("pwa-startup-shell")).toBeHidden();
});

test("keeps ordinary browser loads hidden when the app has not mounted yet", async ({
  page,
}) => {
  await page.clock.install();

  await page.route(/\/assets\/index-[^/]+\.js$/, async (route) => {
    await route.fulfill({
      status: 200,
      contentType: "text/javascript",
      body: "/* browser load still parsing; app has not mounted yet */",
    });
  });

  await page.goto("/");

  await expect(page.getByTestId("pwa-startup-shell")).toBeHidden();
  await page.clock.fastForward(9_000);
  await expect(page.getByTestId("pwa-startup-shell")).toBeHidden();
  await expect(page.getByTestId("pwa-startup-shell-status")).not.toHaveText(
    "App launch failed",
  );
});

test("self-heals a stale standalone shell by promoting a waiting service worker", async ({
  page,
}) => {
  await forceStandaloneLaunchShell(page);
  await stubServiceWorkerForBootRecovery(page, "waiting");

  let entryRequests = 0;
  await page.route(/\/assets\/index-[^/]+\.js$/, async (route) => {
    entryRequests += 1;
    if (entryRequests === 1) {
      await route.fulfill({
        status: 404,
        contentType: "text/javascript",
        body: "/* stale shell */",
      });
      return;
    }
    await route.continue();
  });

  await page.goto("/");

  await expect(page.getByTestId("pwa-startup-shell")).toBeVisible();
  await expect.poll(() => entryRequests).toBeGreaterThan(1);
  await expect(page.getByTestId("dashboard")).toBeVisible();
  await expect(page.getByTestId("pwa-startup-shell")).toBeHidden();
});

test("refreshes the service worker when a stale shell fails before a waiting worker exists", async ({
  page,
}) => {
  await forceStandaloneLaunchShell(page);
  await stubServiceWorkerForBootRecovery(page, "updates-to-waiting");

  let entryRequests = 0;
  await page.route(/\/assets\/index-[^/]+\.js$/, async (route) => {
    entryRequests += 1;
    if (entryRequests === 1) {
      await route.fulfill({
        status: 404,
        contentType: "text/javascript",
        body: "/* stale shell */",
      });
      return;
    }
    await route.continue();
  });

  await page.goto("/");

  await expect(page.getByTestId("pwa-startup-shell")).toBeVisible();
  await expect.poll(() => entryRequests).toBeGreaterThan(1);
  await expect(page.getByTestId("dashboard")).toBeVisible();
  await expect(page.getByTestId("pwa-startup-shell")).toBeHidden();
});

test("shows repair actions when a controlled browser launch crashes before mount", async ({
  page,
}) => {
  await stubServiceWorkerForBootRecovery(page, "none");

  await page.route(/\/assets\/index-[^/]+\.js$/, async (route) => {
    await route.fulfill({
      status: 200,
      contentType: "text/javascript",
      body: "throw new Error('legacy bundle crash before mount');",
    });
  });

  await page.goto("/");

  await expect(page.getByTestId("pwa-startup-shell-status")).toHaveText(
    "App launch failed",
    { timeout: 12_000 },
  );
  await expect(page.getByTestId("pwa-startup-shell-repair")).toBeVisible();
  await expect(
    page.getByText(/without touching saved devices or theme/i),
  ).toBeVisible();
});

test("uses the failure shell repair action without clearing saved devices", async ({
  page,
}) => {
  const storageKey = "isolapurr_usb_hub.devices";
  const device = {
    id: "aabbcc001122",
    name: "Demo Hub",
    baseUrl: "http://isolapurr-usb-hub-aabbcc001122.local",
  };

  await forceStandaloneLaunchShell(page);
  await stubServiceWorkerForBootRecovery(page, "none");
  await page.addInitScript(
    ({ storageKey, device }) => {
      window.localStorage.setItem(storageKey, JSON.stringify([device]));
    },
    { storageKey, device },
  );

  let entryRequests = 0;
  await page.route(/\/assets\/index-[^/]+\.js$/, async (route) => {
    entryRequests += 1;
    if (entryRequests === 1) {
      await route.fulfill({
        status: 404,
        contentType: "text/javascript",
        body: "/* missing entry bundle */",
      });
      return;
    }
    await route.continue();
  });

  await page.goto("/");

  await expect(page.getByTestId("pwa-startup-shell-status")).toHaveText(
    "App launch failed",
  );
  await expect(
    page.getByText(/without touching saved devices or theme/i),
  ).toBeVisible();

  await page.getByTestId("pwa-startup-shell-repair").click();

  const desktopSidebar = page.locator("aside");
  await expect(desktopSidebar.getByTestId("device-list")).toBeVisible();
  await expect(
    desktopSidebar.getByTestId("device-card-aabbcc001122"),
  ).toBeVisible();
  await expect(page.getByTestId("pwa-startup-shell")).toBeHidden();
});
