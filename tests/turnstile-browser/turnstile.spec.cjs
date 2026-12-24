const { test, expect } = require("@playwright/test");

test("official Turnstile test key returns the documented dummy token in Chromium", async ({ page }) => {
  const pageErrors = [];
  page.on("pageerror", error => pageErrors.push(error.message));

  await page.goto("/", { waitUntil: "domcontentloaded" });

  await page.waitForFunction(() => {
    const state = window.__turnstileSmoke && window.__turnstileSmoke.state;
    return [
      "success",
      "api-unavailable",
      "ready-threw",
      "render-threw",
      "error-callback",
      "unsupported",
      "expired",
      "timeout"
    ].includes(state);
  }, null, { timeout: 30_000 });

  const result = await page.evaluate(() => window.__turnstileSmoke);

  expect(result.apiAvailable, JSON.stringify(result)).toBe(true);
  expect(result.readyCalled, JSON.stringify(result)).toBe(true);
  expect(result.renderCalled, JSON.stringify(result)).toBe(true);
  expect(result.state, JSON.stringify(result)).toBe("success");
  expect(result.widgetId, JSON.stringify(result)).toBeTruthy();
  expect(result.token).toBe("XXXX.DUMMY.TOKEN.XXXX");
  expect(pageErrors).toEqual([]);
});
