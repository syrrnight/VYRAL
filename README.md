<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="core/brand/icons/aveu-mark-white.svg">
  <img src="core/brand/icons/aveu-mark-black.svg" alt="" width="108">
</picture>

# aveu

**A music player built around YouTube Music.**

Android · Android TV · Windows · macOS · Linux · Web

[**Get aveu**](#get-aveu) · [**Features**](#features) · [**Contribute**](CONTRIBUTING.md) · [**Website**](https://aveu-syrrnight.syrrnight.workers.dev/)

[![GPL v3](https://img.shields.io/badge/license-GPL--3.0-black?style=flat-square)](LICENSE)

<img src="core/brand/banners/website-social-card.png" alt="aveu across Android, Android TV, web, and desktop" width="800">

</div>

## Features

| Find what to play | Make it yours |
| --- | --- |
| **Discover music** through Explore, radio, search, moods, and genres. | **Shape playback** with synced lyrics, audio controls, and theme options. |
| **Build a library** with songs, artists, playlists, and downloads. Android’s Local Only mode keeps library changes on the device while you listen online. | **Listen Together** in a shared room with a synchronized queue. |
| **Take it to the TV** with an interface built for remote navigation. | **Use desktop integrations** such as Discord Rich Presence, Last.fm, playlist transfer, and a mini player. |

## Get aveu

[**Browse releases**](https://github.com/syrrnight/aveu/releases) for published downloads. To try a development APK for an Android phone, tablet, or TV, open a successful [Check workflow run](https://github.com/syrrnight/aveu/actions/workflows/check.yml) and download its aveu debug artifact.

| Platform | Source |
| --- | --- |
| Android phones and tablets | [Mobile app](app/android/mobile) |
| Android TV and Google TV | [TV app](app/android/tv) |
| Windows, macOS, and Linux | [Native Rust app](app/desktop) |
| Web, Chromium, and Firefox | [Web player](app/web/app) · [Browser extension](app/web/extension) |

## Build from source

- **Android**: Open `app/android` in Android Studio or build with the Gradle wrapper. Use JDK 17 and the Android SDK.
- **Desktop**: Run `cargo build --locked --release --manifest-path app/desktop/Cargo.toml` from the repository root. Packaging scripts are available for [Windows](app/desktop/windows), [Linux](app/desktop/linux), and [macOS](app/desktop/macos). Windows MSI packaging uses WiX 3.14. Desktop Last.fm sign-in requires `LASTFM_API_KEY` and `LASTFM_SECRET` at build time.
- **Web and extension**: Run `pnpm install --frozen-lockfile` and `pnpm build` from `app/web`.
- **Website**: Run `node website/build.mjs` from the repository root.

See the [contribution guide](CONTRIBUTING.md#local-checks) for the commands used to verify changes. Shared Kotlin, native audio, Rust, branding, and the Listen Together server live in [core](core).

## Project links

[Contributing](CONTRIBUTING.md) · [Contributors](https://github.com/syrrnight/aveu/graphs/contributors) · [Code of conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [License](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.md)

Maintained by [night](https://github.com/syrrnight).
