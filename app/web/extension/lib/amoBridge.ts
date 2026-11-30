import {
  BRIDGE_PROTOCOL,
  errorResponse,
  isBridgeRequest,
  okResponse,
  type BridgeRequest,
  type BridgeResponse,
  type Capability,
} from '@aveu/shared/bridge';
import { hasAttestationConsent } from './amoConsent';
import { grantedOrigins, lyricsFetch, requestOrigins } from './lyricsFetch';
import { installRules } from './rules';
import { anonymousYtFetch } from './ytFetch';

async function handle(request: BridgeRequest): Promise<BridgeResponse> {
  if (request.protocol !== BRIDGE_PROTOCOL) {
    return errorResponse(request.id, 'protocol', 'Update the aveu player or the extension.');
  }
  try {
    switch (request.method) {
      case 'ping': {
        const capabilities: Capability[] = ['yt', 'lyrics'];
        if (await hasAttestationConsent()) capabilities.push('yt.attestation');
        return okResponse<'ping'>(request.id, {
          version: browser.runtime.getManifest().version,
          protocol: BRIDGE_PROTOCOL,
          browser: 'firefox',
          capabilities,
        });
      }
      case 'yt.fetch': {
        const params = (request as BridgeRequest<'yt.fetch'>).params;
        if (params.auth || !(await hasAttestationConsent())) {
          return errorResponse(request.id, 'permission', 'Allow playback verification in the aveu toolbar popup.');
        }
        return okResponse<'yt.fetch'>(request.id, await anonymousYtFetch(params));
      }
      case 'lyrics.fetch':
        return okResponse<'lyrics.fetch'>(request.id, await lyricsFetch((request as BridgeRequest<'lyrics.fetch'>).params));
      case 'lyrics.permissions':
        return okResponse<'lyrics.permissions'>(request.id, {
          granted: await grantedOrigins((request as BridgeRequest<'lyrics.permissions'>).params.origins ?? []),
        });
      case 'lyrics.requestPermissions':
        await requestOrigins((request as BridgeRequest<'lyrics.requestPermissions'>).params.origins ?? []);
        return okResponse<'lyrics.requestPermissions'>(request.id, {});
      default:
        return errorResponse(request.id, 'unsupported', 'This feature is unavailable in the Firefox store edition.');
    }
  } catch (error) {
    const code = (error as { code?: string }).code;
    return errorResponse(
      request.id,
      code === 'forbidden' || code === 'permission' ? code : 'internal',
      error instanceof Error ? error.message : String(error),
    );
  }
}

export function startAmoBridge(origins: string[]): void {
  const allowedOrigins = new Set(origins);
  const refreshRules = () =>
    installRules(origins, origins[0]).catch((error: unknown) => console.error('aveu: installing rules failed', error));
  browser.runtime.onInstalled.addListener(refreshRules);
  browser.runtime.onStartup.addListener(refreshRules);
  browser.runtime.onMessage.addListener((message, sender, sendResponse) => {
    if (sender.id !== browser.runtime.id || !isBridgeRequest(message)) return false;
    const origin = sender.origin ?? (sender.url && new URL(sender.url).origin);
    if (!origin || !allowedOrigins.has(origin)) return false;
    void handle(message).then(sendResponse);
    return true;
  });
}
