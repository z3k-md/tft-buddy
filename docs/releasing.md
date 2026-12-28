# Releasing

1. Add the version to the top of `CHANGELOG.md`: a few short lines about what players will notice. Settings and the release page show them.
2. Land it on `develop`.
3. From a clean checkout of `develop`, run `scripts/release.sh 0.2.0`. It runs the checks, bumps the version and fast-forwards `main`.

Pushing `main` runs `.github/workflows/release.yml`, which builds and publishes the release. Never change a published version: fix it with the next one.

## Updates

Installed copies check `https://tftbuddy.zee.md/update/latest.json` at start and every hour. `site/vercel.json` passes that on to the newest release. An update downloads in the background and installs once TFT and the planner have been closed for ten seconds.

## Secrets

- `TAURI_SIGNING_PRIVATE_KEY` signs updates. Its public half is in `tauri.conf.json`. If it's lost, installed copies can never update again.
- The Mac build is off until the repository variable `RELEASE_MAC` is `true`. It needs `APPLE_CERTIFICATE` (the Developer ID certificate, a `.p12` in base64), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (an app-specific one) and `APPLE_TEAM_ID`.

The Windows installer has no code signature, so SmartScreen warns on the first download.

## Site

`site` deploys on Vercel: `main` to https://tftbuddy.zee.md and `develop` to https://tftbuddy-develop.zee.md. `python -m http.server -d site/public` serves it locally.

https://tftbuddy-catalog.zee.md passes `/api/pack`, `/api/setpack` and `/api/boards/<name>` on to the bucket the stats are published to. Installed apps have that address built in, so it must keep working.
