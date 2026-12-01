import test from "node:test";
import assert from "node:assert/strict";
import { shareResponse } from "../src/shares.mjs";

test("share links cover all music targets and retain a browser fallback", async () => {
  const fallback = {
    track: "https://music.youtube.com/watch?v=abc_123",
    album: "https://music.youtube.com/browse/MPRE_123",
    playlist: "https://music.youtube.com/playlist?list=PL_123",
    artist: "https://music.youtube.com/channel/UC_123",
  };
  for (const [kind, url] of Object.entries(fallback)) {
    const response = shareResponse(`/music/${kind}/${url.split(/[?=/]/).at(-1)}`);
    // Artist and album ids are the last path segment too; playlist id is the query value.
    assert.equal(response.status, 200);
    const html = await response.text();
    assert.match(html, new RegExp(`aveu://music/${kind}/`));
    assert.ok(html.includes(url));
    assert.match(html, /Open in aveu/);
  }
});

test("Android App Links association includes mobile and TV release packages", async () => {
  const response = shareResponse("/.well-known/assetlinks.json");
  assert.equal(response.headers.get("content-type"), "application/json; charset=utf-8");
  const links = await response.json();
  assert.deepEqual(links.map(({ target }) => target.package_name), ["app.aveu.night", "app.aveu.night.tv"]);
  assert.ok(links.every(({ target }) => target.sha256_cert_fingerprints.length === 1));
});

test("party invite links open aveu and keep the code visible as fallback", async () => {
  const response = shareResponse("/invite/abc123");
  assert.equal(response.status, 200);
  const html = await response.text();
  assert.match(html, /aveu:\/\/party\/ABC123/);
  assert.match(html, /ABC123/);
});

test("Replay shares open the Replay screen in aveu", async () => {
  const response = shareResponse("/replay");
  assert.equal(response.status, 200);
  const html = await response.text();
  assert.match(html, /aveu:\/\/replay/);
  assert.match(html, /Open Replay/);
});

test("invalid music share paths are rejected", () => {
  assert.equal(shareResponse("/music/party/ABC123").status, 404);
  assert.equal(shareResponse("/music/track/a/b"), null);
  assert.equal(shareResponse("/music/track/%3Cscript%3E").status, 404);
});
