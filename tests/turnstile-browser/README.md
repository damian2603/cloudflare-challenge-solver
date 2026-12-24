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

## Worker diagnostics (Windows CMD)

The Rust runtime can optionally save the JavaScript source and basic metadata
for each Worker it executes. This is disabled by default. From the directory
containing `cf-solve.exe`:

```cmd
mkdir worker-dump 2>nul
set CF_LOG=1
set CF_DUMP_WORKERS=worker-dump
cf-solve.exe "https://example.com/" --sitekey "1x00000000000000000000AA" --wait 20 > cf-turnstile-debug.log 2>&1
set CF_LOG=
set CF_DUMP_WORKERS=
type cf-turnstile-debug.log
dir worker-dump
```

Each worker is saved as `worker-N.js` with a companion `worker-N.json`
describing its URL, module mode, execution path, and source size. Dump files
may contain third-party JavaScript; keep them local and review them before
sharing. These diagnostics do not change Worker execution or alter Turnstile
results.
