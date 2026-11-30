const EXTENSION_RELEASE_VERSION = '1.0.0';
const EXTENSION_RELEASE_URL = `https://github.com/syrrnight/aveu/releases/download/v${EXTENSION_RELEASE_VERSION}`;

/** Build-time configuration, from Vite's `VITE_*` environment variables. */
export const config = {
  /** Pinned in development by the manifest `key` (web/extension/wxt.config.ts). */
  chromiumExtensionId: import.meta.env.VITE_EXTENSION_ID_CHROMIUM || DEV_EXTENSION_ID,
  firefoxStoreBuild: import.meta.env.VITE_FIREFOX_STORE_BUILD === '1',
  firefoxStoreUrl: import.meta.env.VITE_FIREFOX_STORE_URL,
  /** The one-time browser extension release, used when no local packages are published. */
  extensionReleaseVersion: EXTENSION_RELEASE_VERSION,
  extensionChromeUrl:
    import.meta.env.VITE_EXTENSION_CHROME_URL || `${EXTENSION_RELEASE_URL}/aveu-extension-chromium-${EXTENSION_RELEASE_VERSION}.zip`,
  extensionFirefoxUrl:
    import.meta.env.VITE_EXTENSION_FIREFOX_URL || `${EXTENSION_RELEASE_URL}/aveu-extension-firefox-${EXTENSION_RELEASE_VERSION}.zip`,
  /** The version the zips above hold, for the "update available" notice. */
  extensionManifestUrl: import.meta.env.VITE_EXTENSION_MANIFEST_URL || '/downloads/extension.json',
  androidAppUrl: import.meta.env.VITE_ANDROID_APP_URL || 'https://github.com/syrrnight/aveu/releases/latest',
  partyBackupServerUrl: import.meta.env.VITE_PARTY_BACKUP_SERVER_URL ?? 'https://aveu-listen-together.onrender.com',
  partyServerUrl: import.meta.env.VITE_PARTY_SERVER_URL ?? 'https://aveu.syrrnight.workers.dev',
} as const;
