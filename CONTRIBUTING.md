# Contributing to aveu

Thanks for helping improve aveu. Bug reports, translations, accessibility fixes, and tested code changes are welcome.

[Open an issue](https://github.com/syrrnight/aveu/issues) · [Code of conduct](CODE_OF_CONDUCT.md) · [Report a vulnerability](SECURITY.md)

## Report an issue

Check existing issues, then include the platform, app version or commit, and steps to reproduce. Say what you expected and what happened. For provider or connection issues, include the provider and whether you were signed in. Remove account information, session cookies, and tokens from logs or screenshots before sharing.

## Send a pull request

1. Fork the repository and create a branch from `main`. For changes that affect multiple platforms or alter a feature’s behavior, open an issue first so the intended behavior is clear.
2. Follow nearby code and keep the diff focused. Test the platforms that use the code you changed. Include a before and after screenshot or a short recording for visible changes.
3. Open a pull request that explains what changed, which platforms you verified, and the checks you ran. Keep copyright headers and update [the third-party notices](THIRD_PARTY_NOTICES.md) when you add code, assets, or dependencies that carry attribution or license terms.

## Local checks

Run the commands for the parts you touched. Use `gradlew.bat` in PowerShell.

| Area | Directory | Commands |
| --- | --- | --- |
| Android and TV · JDK 17, Android SDK | `app/android` | `./gradlew :app:testDevDebugUnitTest :tv:testDevDebugUnitTest :shared:jvmTest` and `./gradlew :app:assembleDevDebug :tv:assembleDevDebug` |
| Desktop · Rust and a native toolchain | Repository root | `cargo test --locked --manifest-path app/desktop/Cargo.toml` and `cargo build --locked --release --manifest-path app/desktop/Cargo.toml` |
| Web player and extension · Node.js 22+ and pnpm | `app/web` | `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm test`, and `pnpm build` |
| Listen Together · Node.js and npm | `core/listen-together` | `npm ci` and `npm test` |
| Public website | Repository root | `node website/build.mjs` |

For Listen Together development, `npm start` runs the Node server and `npm run dev:worker` runs the Cloudflare Worker locally. Keep local credentials, packaged binaries, and reference archives out of pull requests.
