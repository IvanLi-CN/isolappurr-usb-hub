import { expect, test } from "@playwright/test";

test("opens add device modal with supported connection methods (web)", async ({
  page,
}) => {
  const storageKey = "isolapurr_usb_hub.devices";
  await page.addInitScript(
    ({ storageKey }) => {
      window.localStorage.setItem(storageKey, JSON.stringify([]));
    },
    { storageKey },
  );

  await page.goto("/");

  await page
    .getByTestId("device-list")
    .getByRole("button", { name: "+ Add" })
    .click();

  const dialog = page.getByTestId("add-device-dialog");
  await expect(dialog).toBeVisible();

  await expect(
    dialog.getByText("Auto discovery", { exact: true }),
  ).toBeVisible();
  await expect(
    dialog.getByText("IP scan (advanced)", { exact: true }),
  ).toBeVisible();

  await dialog.getByRole("tab", { name: /Web Serial/ }).click();
  await expect(
    dialog.getByText("Add by Web Serial", { exact: true }),
  ).toBeVisible();
  await expect(
    dialog.getByRole("button", { name: "Connect and add" }),
  ).toBeVisible();

  await dialog.getByRole("tab", { name: /Local USB/ }).click();
  await expect(
    dialog.getByText("Add by Local USB", { exact: true }),
  ).toBeVisible();
  await expect(
    dialog.getByText(
      "Use the local desktop service to read the connected hub over USB and add it here.",
      { exact: true },
    ),
  ).toBeVisible();
});

test("renders standalone 404 fallback for unknown routes", async ({ page }) => {
  await page.goto("/missing-route");

  await expect(page.getByTestId("not-found")).toBeVisible();
  await expect(page.getByTestId("error-state-full-page")).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Page not found" }),
  ).toBeVisible();
  await expect(page.getByTestId("not-found-path")).toContainText(
    "Missing path:",
  );
  await expect(page.getByTestId("not-found-path")).toContainText(
    "/missing-route",
  );
  await expect(page.getByTestId("device-list")).toHaveCount(0);
  await expect(page.getByRole("link", { name: "Dashboard" })).toHaveAttribute(
    "href",
    "/",
  );
  await expect(page.getByRole("link", { name: "About" })).toHaveAttribute(
    "href",
    "/about",
  );
});

test("renders the repeatable firmware probe state in the demo workbench", async ({
  page,
}) => {
  await page.goto("/flash/?demo=true&webUsb=authorized&probe=reading");

  await expect(page.getByTestId("firmware-flash-page")).toBeVisible();
  await expect(page.getByText("Reading target identity…")).toBeVisible();
  await expect(page.getByText("Serial link", { exact: true })).toBeVisible();
  await expect(
    page.getByTestId("firmware-flash-probe-countdown"),
  ).toBeVisible();
  await expect(page.getByText("Probe window", { exact: true })).toBeVisible();
});

test("keeps the probe countdown hidden before a demo read starts", async ({
  page,
}) => {
  await page.goto("/flash/?demo=true&webUsb=authorized");

  await expect(page.getByTestId("firmware-flash-page")).toBeVisible();
  await expect(page.getByText("Probe window", { exact: true })).toHaveCount(0);
});

test("renders an actionable Web Serial timeout in the demo workbench", async ({
  page,
}) => {
  await page.goto("/flash/?demo=true&webUsb=authorized&probe=timeout");

  await expect(
    page.getByText("Probe timed out.", { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByText(
      "The selected Web USB device did not respond within 5 seconds. Reconnect and try again.",
      { exact: true },
    ),
  ).toBeVisible();
  await expect(page.getByText("Probing", { exact: true })).toHaveCount(0);
  await expect(page.getByText("Probe window", { exact: true })).toHaveCount(0);
});
