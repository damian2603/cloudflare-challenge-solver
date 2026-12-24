# Turnstile browser smoke test

This is an isolated integration test for the browser-side Turnstile lifecycle.
It uses only Cloudflare's documented **always-pass test sitekey**:

`1x00000000000000000000AA`

The test asserts that a real Chromium browser can load the API, call
`turnstile.ready()`, render the widget, and receive the documented dummy token
`XXXX.DUMMY.TOKEN.XXXX`.

The test also attaches a sanitized `turnstile-diagnostics.json` report containing
the Chromium version, lifecycle state, JavaScript and console errors, failed
requests, Cloudflare response status codes, iframe events, and an ordered
timeline. URL query strings and token values are not included in the report.
The report is attached to the Playwright test result, written to
`turnstile-diagnostics.json`, and uploaded by GitHub Actions even when the
test fails.

This test is intentionally separate from `cf-solve`. It does not use a
production sitekey, access a protected third-party page, create a production
token, or attempt to make the custom V8/DOM runtime appear to be a supported
browser. A passing result establishes the supported-browser baseline only; it
does not establish that the custom runtime is compatible with Turnstile.

## Run locally

Requires Node.js 22 or newer.

```powershell
cd tests/turnstile-browser
npm install
npx playwright install chromium
npm test
```

The test page is served only on `127.0.0.1:4173`. No secret key is used.
