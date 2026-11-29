# aveu

Music player for Android phones, Android TV, web browsers, and browser extensions.

## Project layout

- `app/android/mobile` contains the Android phone app.
- `app/android/tv` contains the Android TV app.
- `app/web/app` contains the web player.
- `app/web/extension` contains the browser extension.
- `core/shared` and `core/shared-ui` hold Kotlin code shared by mobile and TV.
- `core/native` holds the shared native audio code.
- `core/brand` holds aveu artwork and screenshots.
- `core/listen-together` holds the JavaScript party server deployed to Cloudflare and Render.
- `website` contains the public aveu website source.

Desktop releases can later be added under `app/desktop/windows` and `app/desktop/linux`.

## Local checks

From `app/android`, run `gradlew :app:testDevDebugUnitTest :tv:testDevDebugUnitTest :shared:jvmTest` and `gradlew :app:assembleDevDebug :tv:assembleDevDebug`.

From `app/web`, run `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm test`, and `pnpm build`.

From `core/listen-together`, run `npm ci` and `npm test`. Use `npm start` to run the Render-compatible server, or `npm run dev:worker` to run its Cloudflare Worker implementation locally.

Third-party license terms and required notices are collected in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
