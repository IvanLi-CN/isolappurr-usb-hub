import { expect, type Page, test } from "@playwright/test";

async function mockPwaInstallState(
  page: Page,
  {
    autoAppInstalled = false,
    displayMode = "browser",
    overlayVisible = false,
    promptOutcome = "accepted",
  }: {
    autoAppInstalled?: boolean;
    displayMode?: "browser" | "standalone";
    overlayVisible?: boolean;
    promptOutcome?: "accepted" | "dismissed";
  } = {},
) {
  await page.addInitScript(
    ({ autoAppInstalled, displayMode, overlayVisible, promptOutcome }) => {
      class MockWindowControlsOverlay extends EventTarget {
        visible;

        constructor(initialVisible) {
          super();
          this.visible = initialVisible;
        }

        getTitlebarAreaRect() {
          return new DOMRect(0, 0, 0, 0);
        }
      }

      const overlay = new MockWindowControlsOverlay(overlayVisible);
      Object.defineProperty(navigator, "windowControlsOverlay", {
        configurable: true,
        value: overlay,
      });

      const originalMatchMedia = window.matchMedia.bind(window);
      window.matchMedia = (query) => {
        const mediaQueryList = originalMatchMedia(query);
        if (query === "(display-mode: standalone)") {
          Object.defineProperty(mediaQueryList, "matches", {
            configurable: true,
            get: () => displayMode === "standalone",
          });
        }
        if (query === "(display-mode: minimal-ui)") {
          Object.defineProperty(mediaQueryList, "matches", {
            configurable: true,
            get: () => false,
          });
        }
        if (query === "(display-mode: fullscreen)") {
          Object.defineProperty(mediaQueryList, "matches", {
            configurable: true,
            get: () => false,
          });
        }
        return mediaQueryList;
      };

      window.__mockInstallPromptCalls = 0;
      window.__dispatchMockBeforeInstallPrompt = () => {
        const event = new Event("beforeinstallprompt", {
          cancelable: true,
        });
        Object.defineProperty(event, "platforms", {
          configurable: true,
          value: ["web"],
        });
        Object.defineProperty(event, "prompt", {
          configurable: true,
          value: async () => {
            window.__mockInstallPromptCalls += 1;
            if (autoAppInstalled) {
              window.dispatchEvent(new Event("appinstalled"));
            }
          },
        });
        Object.defineProperty(event, "userChoice", {
          configurable: true,
          value: Promise.resolve({
            outcome: promptOutcome,
            platform: "web",
          }),
        });
        window.dispatchEvent(event);
      };
    },
    { autoAppInstalled, displayMode, overlayVisible, promptOutcome },
  );
}

test("publishes PWA metadata and offline app shell", async ({
  page,
  context,
}) => {
  await page.goto("/");

  const manifestHref = await page
    .locator('link[rel="manifest"]')
    .getAttribute("href");
  expect(manifestHref).toBeTruthy();

  const manifest = await page.request.get(
    manifestHref ?? "/manifest.webmanifest",
  );
  expect(manifest.ok()).toBe(true);
  const manifestJson = await manifest.json();
  const installIconVersions = manifestJson.icons.map((icon: { src: string }) =>
    new URL(icon.src, "https://isolapurr.example").searchParams.get("v"),
  );
  expect([...new Set(installIconVersions)]).toHaveLength(1);
  expect(installIconVersions[0]).toMatch(/^[0-9a-f]{12}$/);
  expect(manifestJson.icons).toEqual(
    expect.arrayContaining([
      expect.objectContaining({
        src: expect.stringMatching(/^icons\/pwa-192\.png\?v=[0-9a-f]{12}$/),
        purpose: "any",
      }),
      expect.objectContaining({
        src: expect.stringMatching(/^icons\/pwa-512\.png\?v=[0-9a-f]{12}$/),
        purpose: "any",
      }),
      expect.objectContaining({
        src: expect.stringMatching(
          /^icons\/maskable-192\.png\?v=[0-9a-f]{12}$/,
        ),
        purpose: "maskable",
      }),
      expect.objectContaining({
        src: expect.stringMatching(
          /^icons\/maskable-512\.png\?v=[0-9a-f]{12}$/,
        ),
        purpose: "maskable",
      }),
    ]),
  );
  expect(manifestJson.shortcuts).toEqual(
    expect.arrayContaining([
      expect.objectContaining({
        name: "Dashboard",
        url: ".",
      }),
      expect.objectContaining({
        name: "Firmware flash",
        url: "flash/",
      }),
    ]),
  );
  expect(manifestJson.screenshots).toEqual(
    expect.arrayContaining([
      expect.objectContaining({
        src: "pwa/dashboard-wide.png",
        form_factor: "wide",
        sizes: "1440x900",
      }),
      expect.objectContaining({
        src: "pwa/flash-wide.png",
        form_factor: "wide",
        sizes: "1440x900",
      }),
    ]),
  );
  for (const screenshot of manifestJson.screenshots as Array<{ src: string }>) {
    const screenshotAsset = await page.request.get(
      new URL(screenshot.src, page.url()).toString(),
    );
    expect(screenshotAsset.ok()).toBe(true);
  }
  await expect(page.locator('link[rel="icon"][sizes="any"]')).toHaveAttribute(
    "href",
    /favicon\.ico\?v=[0-9a-f]{12}$/,
  );
  await expect(
    page.locator('link[rel="icon"][type="image/svg+xml"]'),
  ).toHaveAttribute("href", /isolapurr-mark\.svg\?v=[0-9a-f]{12}$/);
  await expect(page.locator('link[rel="apple-touch-icon"]')).toHaveAttribute(
    "href",
    /apple-touch-icon\.png\?v=[0-9a-f]{12}$/,
  );
  await expect(
    page.locator('meta[name="mobile-web-app-capable"]'),
  ).toHaveAttribute("content", "yes");
  await expect(page.locator('script[src$="boot-shell.js"]')).toHaveCount(1);
  await expect(page.locator('meta[property="og:image"]')).toHaveAttribute(
    "content",
    /brand\/github-social-preview\.png$/,
  );
  await expect(page.locator('meta[name="twitter:image"]')).toHaveAttribute(
    "content",
    /brand\/github-social-preview\.png$/,
  );

  await page.waitForFunction(async () => {
    const registrations = await navigator.serviceWorker.getRegistrations();
    return registrations.length > 0;
  });
  await page.reload();
  await page.waitForFunction(() => navigator.serviceWorker.controller !== null);

  await context.setOffline(true);
  await page.goto("/");
  await expect(page.getByTestId("dashboard")).toBeVisible();
  await page.goto("/flash/");
  await expect(page.getByTestId("firmware-flash-page")).toBeVisible();
  await expect(page.getByText("Firmware source")).toBeVisible();
  await expect(
    page.getByRole("button").filter({ hasText: "v0.5.1" }),
  ).toHaveCount(1);
  await context.setOffline(false);
});

test("refreshes the firmware release list when a PWA update is available", async ({
  page,
}) => {
  let latestVersion = "0.5.1";
  const manifestFor = (version: string) => ({
    schemaVersion: "1",
    repo: "IvanLi-CN/isolappurr-usb-hub",
    generatedAt: "2026-07-22T00:00:00Z",
    releaseCount: 1,
    recoveryTags: [],
    releases: [
      {
        tagName: `v${version}`,
        version,
        publishedAt: "2026-07-22T00:00:00Z",
        prerelease: false,
        catalogPath: `firmware/releases/v${version}/isolapurr-firmware-catalog.json`,
        app: {
          artifactId: `isolapurr-${version}`,
          assetPath: `firmware/releases/v${version}/isolapurr-usb-hub.app.bin`,
          fileName: "isolapurr-usb-hub.app.bin",
          fileKind: "app_bin",
          flashAddress: 0x10000,
        },
        recovery: null,
      },
    ],
  });

  await page.route("**/firmware/releases-manifest.json**", async (route) => {
    await route.fulfill({ json: manifestFor(latestVersion) });
  });

  await page.goto("/flash/");
  await expect(page.getByTestId("firmware-flash-page")).toBeVisible();
  await expect(
    page.getByRole("button").filter({ hasText: "v0.5.1" }),
  ).toHaveCount(1);

  latestVersion = "0.6.7";
  await page.evaluate(() => {
    window.dispatchEvent(new Event("isolapurr:pwa-update-available"));
  });

  await expect(
    page.getByRole("button").filter({ hasText: "v0.6.7" }),
  ).toHaveCount(1);
  await expect(
    page.getByRole("button").filter({ hasText: "v0.5.1" }),
  ).toHaveCount(0);
});

test("shows a native install CTA and then hides it after installation", async ({
  page,
}) => {
  await mockPwaInstallState(page, { autoAppInstalled: true });
  await page.goto("/");
  await page.evaluate(() => {
    const target = window as Window & {
      __dispatchMockBeforeInstallPrompt?: () => void;
    };
    target.__dispatchMockBeforeInstallPrompt?.();
  });

  await expect(
    page.getByTestId("app-header-install-cta-desktop"),
  ).toBeVisible();
  await page.getByTestId("app-header-install-cta-desktop").click();
  await expect(page.getByTestId("app-header-install-cta-desktop")).toHaveCount(
    0,
  );
  await expect(
    page.evaluate(() => {
      const target = window as Window & {
        __mockInstallPromptCalls?: number;
      };
      return target.__mockInstallPromptCalls ?? 0;
    }),
  ).resolves.toBe(1);

  await page.getByRole("link", { name: "About" }).click();
  await expect(page).toHaveURL(/\/about$/);
  await expect(page.getByTestId("about-install-card")).toBeVisible();
  await expect(page.getByTestId("about-install-status")).toContainText(
    "Installed",
  );
  await expect(page.getByTestId("about-install-cta")).toHaveCount(0);
});

test("keeps About fallback copy and reflects installed window chrome state", async ({
  page,
}) => {
  await mockPwaInstallState(page, {
    displayMode: "standalone",
    overlayVisible: true,
  });
  await page.goto("/about");

  await expect(page.getByTestId("app-shell")).toHaveAttribute(
    "data-display-mode",
    "window-controls-overlay",
  );
  await expect(page.getByTestId("app-shell")).toHaveAttribute(
    "data-window-controls-overlay",
    "visible",
  );
  await expect(page.getByTestId("about-install-status")).toContainText(
    "Installed",
  );
  await expect(page.getByText("Dashboard · Firmware flash")).toBeVisible();

  await page.goto("/");
  await expect(page.getByTestId("about-install-card")).toHaveCount(0);
});
