const ATTESTATION_DATA = { data_collection: ['technicalAndInteraction'] };

export function hasAttestationConsent(): Promise<boolean> {
  return browser.permissions.contains(ATTESTATION_DATA as Browser.permissions.Permissions).catch(() => false);
}

export function requestAttestationConsent(): Promise<boolean> {
  return browser.permissions.request(ATTESTATION_DATA as Browser.permissions.Permissions).catch(() => false);
}
