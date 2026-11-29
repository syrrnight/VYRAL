import test from "node:test";
import assert from "node:assert/strict";
import {
  PartyError,
  applyFrame,
  expireMembers,
  joinParty,
  newParty,
  normalizeCode,
  preview,
  snapshot,
} from "../src/core.mjs";

const first = { userId: "u1", deviceId: "d1", displayName: "Night" };
const second = { userId: "u2", deviceId: "d2", displayName: "Listener" };

test("party codes normalize common input errors", () => {
  assert.equal(normalizeCode(" ab-o il2 "), "AB0112");
});

test("create, join, rejoin, and capacity retain member credentials", () => {
  const party = newParty("ABC123", { maxMembers: 2, autoplayEnabled: true }, 1000);
  const host = joinParty(party, first, "", 1000);
  const listener = joinParty(party, second, "", 1001);
  assert.equal(snapshot(party, 1001).playback.autoplayEnabled, true);
  assert.equal(preview(party).memberCount, 2);
  assert.equal(joinParty(party, first, host.token, 1002).token, host.token);
  assert.throws(() => joinParty(party, first, "", 1003), (error) => error instanceof PartyError && error.code === "rejoin_denied");
  assert.throws(() => joinParty(party, { ...second, deviceId: "d3" }, "", 1004), (error) => error.code === "party_full");
  assert.equal(listener.isHost, false);
});

test("controls schedule playback and enforce the host-only policy", () => {
  const party = newParty("ABC123", {}, 1000);
  const host = joinParty(party, first, "", 1000);
  const listener = joinParty(party, second, "", 1001);
  let result = applyFrame(party, host, { type: "control", action: "setTrack", track: { videoId: "song-1", title: "Song", durationMs: 5000 } }, 2000);
  assert.equal(result.frames[0].type, "state");
  assert.equal(snapshot(party, 2000).playback.anchorMs, 2350);
  applyFrame(party, host, { type: "control", action: "setHostOnlyControl", enabled: true }, 2100);
  result = applyFrame(party, listener, { type: "control", action: "pause" }, 2200);
  assert.equal(result.direct.error, "host_only");
});

test("queue frames precede state and duplicate autoplay suggestions are ignored", () => {
  const party = newParty("ABC123", {}, 1000);
  const host = joinParty(party, first, "", 1000);
  const tracks = [
    { videoId: "one", title: "One" },
    { videoId: "suggested", title: "Suggestion", fromAutoplay: true },
    { videoId: "suggested", title: "Duplicate", fromAutoplay: true },
  ];
  let result = applyFrame(party, host, { type: "control", action: "setQueue", queue: tracks, queueIndex: 0 }, 2000);
  assert.deepEqual(result.frames.map((frame) => frame.type), ["queue", "state", "activity"]);
  result = applyFrame(party, host, { type: "control", action: "queueAdd", tracks: [tracks[1]], playNext: false }, 2100);
  assert.deepEqual(result.frames.map((frame) => frame.type), ["state", "activity"]);
  assert.equal(snapshot(party, 2100).queue.items.length, 3);
});

test("disconnected membership expires after the grace period", () => {
  const party = newParty("ABC123", {}, 1000);
  const host = joinParty(party, first, "", 1000);
  host.connected = false;
  assert.equal(expireMembers(party, 46_002).length, 1);
  assert.equal(party.members.length, 0);
});

test("websocket frames rate limit before changing party state", () => {
  const party = newParty("ABC123", {}, 1000);
  const host = joinParty(party, first, "", 1000);
  let result;
  for (let i = 0; i < 31; i += 1) result = applyFrame(party, host, { type: "ping", clientMs: i }, 1000);
  assert.equal(result.direct.error, "rate_limited");
});
