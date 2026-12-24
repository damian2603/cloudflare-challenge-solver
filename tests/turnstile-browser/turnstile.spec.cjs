const { test, expect } = require("@playwright/test");
const fs = require("node:fs");
const path = require("node:path");

function safeUrl(value) {
  try {
    const url = new URL(value);
    return `${url.origin}${url.pathname}`;
  } catch {
    return "<invalid-url>";
  }
}

test("official Turnstile test key returns the documented dummy token in Chromium", async ({ page, browser }, testInfo) => {
  const startedAt = Date.now();
  const timeline = [];
  const pageErrors = [];
  const consoleErrors = [];
  const failedRequests = [];
  const responses = [];
  const frames = [];

  function record(type, details = {}) {
    if (timeline.length >= 250) return;
    timeline.push({
      elapsedMs: Date.now() - startedAt,
      type,
      ...details
    });
  }

  page.on("pageerror", error => {
    const message = error.message.slice(0, 500);
    pageErrors.push(message);
    record("pageerror", { message });
  });

  page.on("console", message => {
    if (message.type() !== "error" && message.type() !== "warning") return;
    const entry = { level: message.type(), message: message.text().slice(0, 500) };
    consoleErrors.push(entry);
    record("console", entry);
  });

  page.on("requestfailed", request => {
    const entry = {
      url: safeUrl(request.url()),
      method: request.method(),
      error: (request.failure()?.errorText || "unknown").slice(0, 300)
    };
    failedRequests.push(entry);
    record("requestfailed", entry);
  });

  page.on("response", response => {
    const url = safeUrl(response.url());
    if (!url.includes("cloudflare.com")) return;
    const entry = { url, status: response.status() };
    if (responses.length < 100) responses.push(entry);
    record("response", entry);
  });

  page.on("frameattached", frame => {
    const entry = { event: "attached", url: safeUrl(frame.url()) };
    frames.push(entry);
    record("frame", entry);
  });

  page.on("framenavigated", frame => {
    const entry = { event: "navigated", url: safeUrl(frame.url()) };
    frames.push(entry);
    record("frame", entry);
  });

  page.on("framedetached", frame => {
    const entry = { event: "detached", url: safeUrl(frame.url()) };
    frames.push(entry);
    record("frame", entry);
  });

  let waitError = null;
  try {
    await page.goto("/", { waitUntil: "domcontentloaded" });
    record("domcontentloaded");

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
  } catch (error) {
    waitError = error.message.slice(0, 500);
    record("wait-error", { message: waitError });
  }

  const pageState = await page.evaluate(() => {
    const value = window.__turnstileSmoke;
    if (!value) return null;
    return {
      state: value.state,
      apiAvailable: value.apiAvailable,
      readyCalled: value.readyCalled,
      renderCalled: value.renderCalled,
      widgetIdPresent: Boolean(value.widgetId),
      tokenPresent: typeof value.token === "string" && value.token.length > 0,
      tokenLength: typeof value.token === "string" ? value.token.length : 0,
      documentedDummyToken: value.token === "XXXX.DUMMY.TOKEN.XXXX",
      error: value.error
    };
  }).catch(error => ({ evaluationError: error.message.slice(0, 300) }));

  const diagnostics = {
    browser: { name: "chromium", version: browser.version() },
    pageUrl: safeUrl(page.url()),
    elapsedMs: Date.now() - startedAt,
    waitError,
    pageState,
    pageErrors,
    consoleErrors,
    failedRequests,
    cloudflareResponses: responses,
    frames,
    timeline
  };

  const report = JSON.stringify(diagnostics, null, 2);
  fs.writeFileSync(path.join(process.cwd(), "turnstile-diagnostics.json"), report, "utf8");
  await testInfo.attach("turnstile-diagnostics.json", {
    body: Buffer.from(report),
    contentType: "application/json"
  });

  expect(waitError, JSON.stringify(diagnostics, null, 2)).toBeNull();
  expect(pageState?.apiAvailable, JSON.stringify(diagnostics, null, 2)).toBe(true);
  expect(pageState?.readyCalled, JSON.stringify(diagnostics, null, 2)).toBe(true);
  expect(pageState?.renderCalled, JSON.stringify(diagnostics, null, 2)).toBe(true);
  expect(pageState?.state, JSON.stringify(diagnostics, null, 2)).toBe("success");
  expect(pageState?.widgetIdPresent, JSON.stringify(diagnostics, null, 2)).toBe(true);
  expect(pageState?.documentedDummyToken, JSON.stringify(diagnostics, null, 2)).toBe(true);
  expect(pageErrors, JSON.stringify(diagnostics, null, 2)).toEqual([]);
});
