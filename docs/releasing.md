# Releasing

1. Add the version to the top of `CHANGELOG.md`: a few short lines about what players will notice. Settings and the release page show them.
2. Land it on `develop`.
3. From a clean checkout of `develop`, run `scripts/release.sh 0.2.0`. It runs the checks, bumps the version and fast-forwards `main`.

Pushing `main` runs `.github/workflows/release.yml`, which builds and publishes the release. Until it has, land no change to `.github/workflows` on `develop`: GitHub may then refuse the tag. Never change a published version: fix it with the next one.

## Updates

Installed copies check `https://tftbuddy.zee.md/update/latest.json` at start and every 15 minutes. `site/vercel.json` passes that on to the newest release. An update downloads in the background and installs as soon as the player isn't in a game: a card in the corner of the screen counts down three seconds, the app restarts in the tray, and a planner that was open opens again. Settings can check at once, and install at once, in a game too.

What counts as a game:

- From its loading screen until its shop has been gone 75 seconds, even if TFT closes meanwhile.
- TFT open, until its lobby has been in sight for 20 seconds. Minimized it's out of sight, as the next game may be loading, and the 20 seconds start over when it's back.

With TFT closed, or its window up in the lobby, an update installs.

Each update installs by the rules of the version it replaces, so a change to them shows only from the release after the one that carries it.

## Secrets

- `TAURI_SIGNING_PRIVATE_KEY` signs updates. Its public half is in `tauri.conf.json`. If it's lost, installed copies can never update again.
- The Mac build is off until the repository variable `RELEASE_MAC` is `true`. It needs `APPLE_CERTIFICATE` (the Developer ID certificate, a `.p12` in base64), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` (an app-specific one) and `APPLE_TEAM_ID`.

The Windows installer has no code signature, so SmartScreen warns on the first download.

## Uninstalling

The uninstaller keeps settings and boards unless its box is ticked. Ticked, it deletes only the files the app writes, listed by name in `src-tauri/nsis/hooks.nsh`: add any new one there and to `scripts/uninstall.test.ts`, which holds the two together. Tauri's own version deletes the app's data folders whole, a dev build's recordings with them, so it stays off. `src-tauri/nsis/English.nsh` is Tauri's text file with that box reworded: compare it with Tauri's when updating the CLI.

## Site

`site` deploys on Vercel: `main` to https://tftbuddy.zee.md and `develop` to https://tftbuddy-develop.zee.md. `python -m http.server -d site/public` serves it locally.

https://tftbuddy-catalog.zee.md passes `/api/pack`, `/api/packs/<sample>`, `/api/setpack` and `/api/boards/<name>` on to the bucket the stats are published to. Installed apps have that address built in, so it must keep working.
