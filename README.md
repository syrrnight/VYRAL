<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="core/brand/icons/aveu-mark-white.svg">
  <img src="core/brand/icons/aveu-mark-black.svg" alt="aveu" width="144">
</picture>

# aveu

### A music player built around YouTube Music

Android · Android TV · Windows · macOS · Linux · Web

[![Latest stable release](https://img.shields.io/github/v/release/syrrnight/aveu?style=for-the-badge&label=stable&labelColor=0d1117)](https://github.com/syrrnight/aveu/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/syrrnight/aveu/total?style=for-the-badge&labelColor=0d1117)](https://github.com/syrrnight/aveu/releases)
[![GPL v3](https://img.shields.io/badge/license-GPL--3.0-30363d?style=for-the-badge&labelColor=0d1117)](LICENSE)
[![Listening now](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Faveu.syrrnight.workers.dev%2Fapi%2Flisteners&query=%24.listeners&style=for-the-badge&label=listening%20now&labelColor=0d1117)](https://aveu.syrrnight.workers.dev/api/listeners)

[**Download**](#download) · [**Features**](#features) · [**Build from source**](#build-from-source) · [**Contribute**](#contributing) · [**Website**](https://aveu-syrrnight.syrrnight.workers.dev/)

<img src="core/brand/banners/website-social-card.png" alt="aveu across Android, Android TV, desktop, and web" width="960">

</div>

---

## Features

<table>
  <tr>
    <td width="50%" valign="top">

### Discovery and library

- **Explore and Radio** with new releases, moods, genres, and stations.
- **Library and Replay** for liked songs, playlists, followed artists, and listening highlights.
- **Local Only** keeps library edits on the device while streaming stays available. **Offline Only** switches to music already on the device.
- **Hide AI-generated music** in supported catalog views using disclosure labels and known artist credits.

    </td>
    <td width="50%" valign="top">

### Playback and sharing

- **Synced lyrics and playback controls** with a choice of lyrics providers and audio settings.
- **Listen Together** with synchronized playback, room links, and QR sharing.
- **Android TV** with a layout built for the remote.
- **Desktop integrations** including Discord Rich Presence, Last.fm, playlist transfer, and a mini player.

    </td>
  </tr>
</table>

Guest streaming depends on YouTube’s availability for the connection. Features vary by platform. The **Listening now** badge refreshes periodically and counts players that have enabled **Share listening status**.

---

## Download

[**Latest stable build**](https://github.com/syrrnight/aveu/releases/latest) · [**All releases and nightlies**](https://github.com/syrrnight/aveu/releases)

| Platform | Release download | Source |
| --- | --- | --- |
| Android phones and tablets | `aveu-v*.apk` | [Mobile](app/android/mobile) |
| Android TV and Google TV | `aveu-tv-v*.apk` | [TV](app/android/tv) |
| Windows x86-64 | MSI installer or portable ZIP | [Windows](app/desktop/windows) |
| macOS Apple silicon | DMG installer or portable ZIP | [macOS](app/desktop/macos) |
| Linux x86-64 | Installer or portable tarball | [Linux](app/desktop/linux) |
| Web | `aveu-web-*.zip` | [Web player](app/web/app) |

The [Chromium and Firefox extensions](https://github.com/syrrnight/aveu/releases/tag/v1.0.0) are distributed with 1.0.0. The [Check workflow](https://github.com/syrrnight/aveu/actions/workflows/check.yml) also provides Android debug APKs.

---

## Build from source

- **Android**: Open `app/android` in Android Studio or build with the Gradle wrapper. Use JDK 17 and the Android SDK.
- **Desktop**: Run `cargo build --locked --release --manifest-path app/desktop/Cargo.toml` from the repository root. Packaging scripts are available for [Windows](app/desktop/windows), [Linux](app/desktop/linux), and [macOS](app/desktop/macos). Windows MSI packaging uses WiX 3.14. Desktop Last.fm sign-in requires `LASTFM_API_KEY` and `LASTFM_SECRET` at build time.
- **Web and extension**: Run `pnpm install --frozen-lockfile` and `pnpm build` from `app/web`.
- **Website**: Run `node website/build.mjs` from the repository root.

See the [contribution guide](CONTRIBUTING.md#local-checks) for the commands used to verify changes. Shared Kotlin, native audio, Rust, branding, and the Listen Together server live in [core](core).

---

## Contributing

[Contributing guide](CONTRIBUTING.md) · [Report an issue](https://github.com/syrrnight/aveu/issues) · [Contributors](https://github.com/syrrnight/aveu/graphs/contributors) · [Code of conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md)

Maintained by [night](https://github.com/syrrnight).

## License

aveu is an independent client. It is distributed under the [GNU General Public License v3.0](LICENSE). See the [third-party notices](THIRD_PARTY_NOTICES.md) for included code and assets.
