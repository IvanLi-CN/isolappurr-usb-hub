import { expect, type Page, test } from "@playwright/test";

function contrastRatio(foreground: string, background: string): number {
  const luminance = (color: string): number => {
    const channels = color
      .match(/[\d.]+/g)
      ?.slice(0, 3)
      .map(Number);
    if (!channels || channels.length !== 3) {
      throw new Error(`Unsupported color: ${color}`);
    }
    const [red, green, blue] = channels.map((channel) => {
      const normalized = channel / 255;
      return normalized <= 0.04045
        ? normalized / 12.92
        : ((normalized + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
  };

  const values = [luminance(foreground), luminance(background)].sort(
    (left, right) => right - left,
  );
  return (values[0] + 0.05) / (values[1] + 0.05);
}

async function routeOnlineDeviceWithLegacyPdDiagnostics(page: Page) {
  const jsonHeaders = {
    "access-control-allow-origin": "*",
    "content-type": "application/json",
  };
  const telemetry = {
    status: "ok",
    voltage_mv: 5000,
    current_ma: 120,
    power_mw: 600,
    sample_uptime_ms: 123456,
  };
  const state = {
    power_enabled: true,
    data_connected: true,
    replugging: false,
    busy: false,
  };
  const capabilities = {
    data_replug: true,
    power_set: true,
  };

  await page.route("**/api/v1/info", async (route) => {
    await route.fulfill({
      body: JSON.stringify({
        device: {
          device_id: "aabbcc001122",
          hostname: "isolapurr-usb-hub-aabbcc001122",
          fqdn: "isolapurr-usb-hub-aabbcc001122.local",
          mac: "aabbcc001122",
          variant: "tps-sw",
          firmware: {
            name: "isolapurr-usb-hub",
            version: "0.8.0",
            build: {
              source_sha: "0123456789abcdef0123456789abcdef01234567",
              dirty: false,
            },
          },
          uptime_ms: 123456,
          wifi: {
            state: "connected",
            ipv4: "192.168.31.224",
            is_static: false,
          },
        },
      }),
      headers: jsonHeaders,
      status: 200,
    });
  });

  await page.route("**/api/v1/ports", async (route) => {
    await route.fulfill({
      body: JSON.stringify({
        capability_schema: 1,
        hub: {
          upstream_connected: true,
          isolated_usb_fault: false,
          isolated_usb_ready: true,
          usb_c_downstream_route: "usb_c",
        },
        ports: [
          {
            portId: "port_a",
            label: "USB-A",
            telemetry,
            state,
            capabilities,
          },
          {
            portId: "port_c",
            label: "USB-C",
            telemetry,
            state,
            capabilities,
          },
        ],
      }),
      headers: jsonHeaders,
      status: 200,
    });
  });

  await page.route("**/api/v1/pd-diagnostics", async (route) => {
    await route.fulfill({
      body: JSON.stringify({
        usb_c_power_enabled: true,
        sw2303_i2c_allowed: true,
        sw2303_profile_applied: true,
        sw2303_stable_reads: 3,
        sw2303_error_latched: false,
        tps_error_latched: false,
        sw2303_readback_config: {
          available: true,
          matches_config: true,
          power_watts: 60,
          protocols: {
            pd: true,
            qc20: false,
            qc30: false,
            fcp: false,
            afc: false,
            scp: false,
            pe20: false,
            bc12: true,
            sfcp: false,
          },
          pd: {
            pps: true,
            fixed_voltages_mv: [5000, 9000, 12000],
          },
          current: {
            pps3_limit_ma: 3000,
            pd_pps_5a: false,
            type_c_broadcast_ma: 3000,
            scp_limit_ma: null,
            fcp_afc_sfcp_limit_ma: null,
          },
          fast_charge: {
            qc20_20v_enabled: false,
            qc30_20v_enabled: false,
            pe20_20v_enabled: false,
            non_pd_12v_enabled: false,
          },
        },
        sw2303_request: { mv: 5000, ma: 3000 },
        sw2303_vbus_mv: 5000,
        sw2303_last_valid_request: { mv: 5000, ma: 3000 },
        active_protocol: "pd",
        display: {
          mode: { kind: "pd", label: "PD" },
          measurements_visible: true,
          badge: { kind: "voltage", label: "5.0 V" },
        },
        usb_c_actual: telemetry,
        tps_setpoint: {
          output_enabled: true,
          discharge_enabled: false,
          mv: 5000,
          iout_limit_ma: 3000,
        },
        tps_iout_limit_readback: {
          enabled: true,
          ma: 3000,
        },
      }),
      headers: jsonHeaders,
      status: 200,
    });
  });
}

test("renders devices list and mock dashboard", async ({ page }) => {
  const storageKey = "isolapurr_usb_hub.devices";
  const themeStorageKey = "isolapurr_usb_hub.theme";
  const device = {
    id: "aabbcc001122",
    name: "Demo Hub",
    baseUrl: "http://isolapurr-usb-hub-aabbcc001122.local",
  };

  await page.addInitScript(
    ({ storageKey, themeStorageKey, device }) => {
      window.localStorage.setItem(storageKey, JSON.stringify([device]));
      window.localStorage.setItem(
        themeStorageKey,
        JSON.stringify("isolapurr-dark"),
      );
    },
    { storageKey, themeStorageKey, device },
  );

  await page.goto("/");

  await expect(page).toHaveTitle("IsolaPurr USB Hub Console");
  await expect(page.locator("html")).toHaveAttribute(
    "data-theme",
    "isolapurr-dark",
  );

  const desktopSidebar = page.locator("aside");
  await expect(desktopSidebar.getByTestId("device-list")).toBeVisible();
  await expect(
    desktopSidebar.getByTestId("device-card-aabbcc001122"),
  ).toBeVisible();
  await expect(
    desktopSidebar.getByTestId("device-card-aabbcc001122"),
  ).not.toHaveAttribute("aria-current");

  await desktopSidebar.getByTestId("device-card-aabbcc001122").click();
  await expect(page.getByTestId("device-dashboard")).toBeVisible();
  await expect(
    desktopSidebar.getByTestId("device-card-aabbcc001122"),
  ).toHaveAttribute("aria-current", "page");
  await expect(
    desktopSidebar.getByTestId("device-selected-marker-aabbcc001122"),
  ).toBeVisible();

  const selectedCard = desktopSidebar.getByTestId("device-card-aabbcc001122");
  const selectionColors = async () =>
    selectedCard.evaluate((card) => {
      const marker = card.querySelector(
        '[data-testid="device-selected-marker-aabbcc001122"]',
      );
      if (!marker) {
        throw new Error("Selected marker is missing");
      }
      const cardStyles = getComputedStyle(card);
      const markerStyles = getComputedStyle(marker);
      return {
        cardBackground: cardStyles.backgroundColor,
        cardBorder: cardStyles.borderColor,
        markerBackground: markerStyles.backgroundColor,
        markerText: markerStyles.color,
      };
    });

  const expectSelectionContrast = async () => {
    await expect
      .poll(async () => {
        const colors = await selectionColors();
        return contrastRatio(colors.cardBorder, colors.cardBackground);
      })
      .toBeGreaterThanOrEqual(3);
    await expect
      .poll(async () => {
        const colors = await selectionColors();
        return contrastRatio(colors.markerText, colors.markerBackground);
      })
      .toBeGreaterThanOrEqual(4.5);
  };

  await expectSelectionContrast();

  await page.reload();
  await expect(page.locator("html")).toHaveAttribute(
    "data-theme",
    "isolapurr-dark",
  );
  await expectSelectionContrast();

  await expect(page.getByTestId("port-card-port_a")).toBeVisible();
  await expect(page.getByTestId("port-card-port_c")).toBeVisible();
});

test("shows the identity-verified live endpoint in the desktop shell header", async ({
  page,
}) => {
  const storageKey = "isolapurr_usb_hub.devices";
  const device = {
    id: "aabbcc001122",
    name: "Demo Hub",
    baseUrl: "http://isolapurr-usb-hub-aabbcc001122.local",
  };

  await page.addInitScript(
    ({ storageKey, device }) => {
      window.localStorage.setItem(storageKey, JSON.stringify([device]));
    },
    { storageKey, device },
  );

  await routeOnlineDeviceWithLegacyPdDiagnostics(page);
  let releaseSavedUrlInfo: (() => void) | undefined;
  let notifySavedUrlInfoStarted: (() => void) | undefined;
  let blockSavedUrlInfo = true;
  const savedUrlInfoStarted = new Promise<void>((resolve) => {
    notifySavedUrlInfoStarted = resolve;
  });
  await page.route("**/api/v1/info", async (route) => {
    if (blockSavedUrlInfo && route.request().url().startsWith(device.baseUrl)) {
      blockSavedUrlInfo = false;
      notifySavedUrlInfoStarted?.();
      await new Promise<void>((resolve) => {
        releaseSavedUrlInfo = resolve;
      });
    }
    await route.fallback();
  });
  await page.goto("/devices/aabbcc001122");
  await savedUrlInfoStarted;

  await expect(page.getByTestId("app-header-device-title")).toHaveText(
    "Demo Hub",
  );

  const discoveredBaseUrl = "http://192.168.31.224";
  await page.evaluate(
    ({ deviceId, baseUrl }) => {
      window.dispatchEvent(
        new CustomEvent("isolapurr-network-link", {
          detail: { deviceId, baseUrl },
        }),
      );
    },
    { deviceId: device.id, baseUrl: discoveredBaseUrl },
  );
  releaseSavedUrlInfo?.();
  await expect(page.getByTestId("app-header-device-subtitle")).toHaveText(
    `id: aabbcc • ${discoveredBaseUrl}`,
  );
  await expect(
    page
      .getByTestId("device-overview-page")
      .getByRole("heading", { name: "Demo Hub" }),
  ).toHaveCount(0);

  await page.goto("/devices/aabbcc001122/power");
  await expect(page.getByTestId("app-header-device-title")).toHaveText(
    "Demo Hub",
  );
  await expect(page.getByTestId("device-power-page")).toBeVisible();
});

test("keeps saved-device dashboard mounted with legacy PD diagnostics", async ({
  page,
}) => {
  const storageKey = "isolapurr_usb_hub.devices";
  const device = {
    id: "aabbcc001122",
    name: "Demo Hub",
    baseUrl: "http://isolapurr-usb-hub-aabbcc001122.local",
  };

  await routeOnlineDeviceWithLegacyPdDiagnostics(page);
  await page.addInitScript(
    ({ storageKey, device }) => {
      window.localStorage.setItem(storageKey, JSON.stringify([device]));
    },
    { storageKey, device },
  );

  await page.goto("/devices/aabbcc001122");

  await expect(page.getByTestId("device-overview-page")).toBeVisible();
  await expect(page.getByTestId("device-dashboard")).toBeVisible();
  await expect(page.getByTestId("port-card-port_a")).toBeVisible();
  await expect(page.getByTestId("port-card-port_c")).toBeVisible();
  await expect(page.getByTestId("dashboard-usb-c-live-mode")).toHaveText("PD");
  await expect(page.getByTestId("dashboard-usb-c-iout-limit")).toHaveText(
    "3.00 A",
  );
  await expect(page.getByTestId("dashboard-usb-c-tmp-temperature")).toHaveCount(
    0,
  );
});

test("uses a mobile device drawer for dashboard and saved-device routes", async ({
  page,
}) => {
  const storageKey = "isolapurr_usb_hub.devices";
  const device = {
    id: "aabbcc001122",
    name: "Demo Hub",
    baseUrl: "http://isolapurr-usb-hub-aabbcc001122.local",
  };

  await page.setViewportSize({ width: 390, height: 844 });
  await page.addInitScript(
    ({ storageKey, device }) => {
      window.localStorage.setItem(storageKey, JSON.stringify([device]));
    },
    { storageKey, device },
  );

  await page.goto("/");

  await expect(
    page.locator("aside").getByTestId("device-list"),
  ).not.toBeVisible();
  await page.getByTestId("mobile-device-drawer-trigger").click();
  await expect(page.getByTestId("mobile-device-drawer")).toBeVisible();

  await page
    .getByTestId("mobile-device-drawer")
    .getByRole("button", { name: "+ Add" })
    .click();
  await expect(page.getByTestId("add-device-dialog")).toBeVisible();
  await expect(page.getByTestId("mobile-device-drawer")).not.toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("add-device-dialog")).not.toBeVisible();

  await page.getByTestId("mobile-device-drawer-trigger").click();
  await page
    .getByTestId("mobile-device-drawer")
    .getByTestId("device-card-aabbcc001122")
    .click();
  await expect(page.getByTestId("mobile-device-drawer")).not.toBeVisible();
  await expect(page.getByTestId("device-overview-page")).toBeVisible();
  await expect(page.getByTestId("app-header-mobile-title")).toHaveText(
    "Demo Hub",
  );

  await page.getByTestId("mobile-device-drawer-trigger").click();
  await page.getByTestId("mobile-device-drawer-about").click();
  await expect(page.getByTestId("about")).toBeVisible();
  await expect(page.getByTestId("mobile-device-drawer")).toHaveCount(0);
});
