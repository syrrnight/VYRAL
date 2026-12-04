# aveu Hi-Res add-on

A self-hosted Qobuz and Tidal stream resolver for aveu. It provides searchable catalog results and direct provider stream URLs with the delivered codec and quality metadata. Audio is not stored or transcoded by this service.

## Run it

1. Copy `.env.example` to `.env` and configure the provider credentials you have access to. Tidal is optional; Qobuz needs its app credentials and a user token or login.
2. Set `ADDON_DOMAIN` to a hostname you control before starting the Caddy compose stack. Keep `PUBLIC_BASE_URL` empty to derive links from requests, or set it to the public HTTPS origin.
3. For private deployments, set `ADDON_PATH_SECRET` to a random value. The service does not claim app-only authentication; the manifest advertises `aveuAuth: false`.
4. Run `docker compose up --build -d`, then check `/healthz` and `/manifest.json` on your configured host.

The add-on uses the same HTTP manifest, search, and stream interface consumed by aveu. Add the deployed service URL from **Settings → Sources**. This source tree does not point the app at a service that has not been deployed.

Provider credentials, token files, runtime data, and logs are excluded from version control.