import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { once } from "node:events";
import { WebSocket } from "ws";

const userAgent = "aveu Listen Together verification/1.0";
const sockets = new Set();
let base = process.env.AVEU_TEST_SERVER?.replace(/\/+$/, "");
const checkStats = !base || process.env.AVEU_TEST_STATS === "1";
let server;
let code;
let hostToken;

before(async () => {
  if (base) return;
  process.env.PORT = "0";
  ({ server } = await import("../src/render.mjs"));
  if (!server.listening) await once(server, "listening");
  base = `http://127.0.0.1:${server.address().port}`;
});

after(async () => {
  try {
    if (hostToken) {
      const response = await json(`/api/parties/${code}/leave`, {
        method: "POST",
        headers: { authorization: `Bearer ${hostToken}` },
      });
      assert.equal(response.status, 200);
    }
  } finally {
    for (const socket of sockets) socket.terminate();
    if (server) await new Promise((resolve) => server.close(resolve));
  }
});

async function json(path, init) {
  const response = await fetch(`${base}${path}`, {
    signal: AbortSignal.timeout(75000),
    ...init,
    headers: { "user-agent": userAgent, ...init?.headers },
  });
  const body = response.headers.get("content-type")?.includes("application/json")
    ? await response.json()
    : await response.text();
  return { status: response.status, body };
}

const browserOrigin = "https://aveu.example";
const useBrowser = process.env.AVEU_TEST_NATIVE_ONLY !== "1";

function openSocket(code, token, browser = false) {
  const url = `${base.replace(/^http/, "ws")}/ws/parties/${code}`;
  const socket = browser
    ? new WebSocket(url, ["aveu.v1", `aveu.token.${token}`], { origin: browserOrigin, handshakeTimeout: 10000 })
    : new WebSocket(url, { headers: { authorization: `Bearer ${token}`, "user-agent": userAgent }, handshakeTimeout: 10000 });
  socket.on("error", () => {});
  sockets.add(socket);
  return socket;
}

function nextFrame(socket, predicate, timeoutMs = 12000) {
  return new Promise((resolve, reject) => {
    const timeout = setTimeout(() => finish(new Error("WebSocket frame timed out")), timeoutMs);
    const cleanup = () => {
      clearTimeout(timeout);
      socket.off("message", onMessage);
      socket.off("error", onError);
    };
    const finish = (error, value) => {
      cleanup();
      if (error) reject(error);
      else resolve(value);
    };
    const onError = (error) => finish(error);
    const onMessage = (raw) => {
      let frame;
      try { frame = JSON.parse(raw.toString()); } catch { return; }
      if (predicate(frame)) finish(null, frame);
    };
    socket.on("message", onMessage);
    socket.on("error", onError);
  });
}

test("aveu preserves party REST and WebSocket behavior", async () => {
  assert.deepEqual(await json("/healthz"), {
    status: 200,
    body: { ok: true, service: "aveu Listen Together" },
  });

  if (useBrowser) {
    const preflight = await fetch(`${base}/api/parties`, {
      method: "OPTIONS",
      headers: { origin: browserOrigin, "access-control-request-method": "POST", "access-control-request-headers": "content-type" },
    });
    assert.equal(preflight.status, 204);
    assert.equal(preflight.headers.get("access-control-allow-origin"), browserOrigin);
  }

  const created = await json("/api/parties", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ userId: "host-user", deviceId: "host-device", displayName: "Night", maxMembers: 3 }),
  });
  assert.equal(created.status, 201);
  ({ code, token: hostToken } = created.body);
  assert.equal((await json(`/api/parties/${code}/preview`)).body.memberCount, 1);

  const joined = await json(`/api/parties/${code}/join`, {
    method: "POST",
    headers: { "content-type": "application/json", authorization: `Bearer ${hostToken}` },
    body: JSON.stringify({ userId: "guest-user", deviceId: "guest-device", displayName: "Listener" }),
  });
  assert.equal(joined.status, 200);
  const guestToken = joined.body.token;
  assert.equal((await json(`/api/parties/${code}`, { headers: { authorization: `Bearer ${hostToken}` } })).body.members.length, 2);

  const host = openSocket(code, hostToken);
  const guest = openSocket(code, guestToken, useBrowser);
  const [hostWelcome, guestWelcome] = await Promise.all([
    nextFrame(host, (frame) => frame.type === "welcome"),
    nextFrame(guest, (frame) => frame.type === "welcome"),
  ]);
  assert.equal(guest.protocol, useBrowser ? "aveu.v1" : "");
  assert.equal(hostWelcome.you.isHost, true);
  assert.equal(guestWelcome.you.isHost, false);

  if (checkStats) {
    const duplicate = openSocket(code, hostToken);
    await nextFrame(duplicate, (frame) => frame.type === "welcome");
    const stats = await fetch(`${base}/api/stats`, { headers: { origin: "null" } });
    assert.equal(stats.status, 200);
    assert.equal(stats.headers.get("access-control-allow-origin"), "*");
    assert.deepEqual(await stats.json(), { connectedListeners: 2, activeRooms: 1 });
    duplicate.close();
  }

  const playing = nextFrame(guest, (frame) => frame.type === "state" && frame.playback.track?.videoId === "track-1");
  host.send(JSON.stringify({ type: "control", action: "setTrack", track: { videoId: "track-1", title: "Track one" } }));
  assert.equal((await playing).playback.track.videoId, "track-1");

  const queue = nextFrame(guest, (frame) => frame.type === "queue");
  host.send(JSON.stringify({ type: "control", action: "queueAdd", track: { videoId: "track-2", title: "Track two" } }));
  assert.deepEqual((await queue).queue.items.map((track) => track.videoId), ["track-2"]);

  const pong = nextFrame(guest, (frame) => frame.type === "pong");
  guest.send(JSON.stringify({ type: "ping", clientMs: 42 }));
  assert.equal((await pong).clientMs, 42);

  const hostMembers = nextFrame(host, (frame) => frame.type === "members" && frame.hostOnlyControl === true);
  const guestMembers = nextFrame(guest, (frame) => frame.type === "members" && frame.hostOnlyControl === true);
  host.send(JSON.stringify({ type: "control", action: "setHostOnlyControl", enabled: true }));
  await Promise.all([hostMembers, guestMembers]);

  const denied = nextFrame(guest, (frame) => frame.type === "error" && frame.error === "host_only");
  guest.send(JSON.stringify({ type: "control", action: "pause" }));
  await denied;

  const remaining = nextFrame(host, (frame) => frame.type === "members" && frame.members.length === 1);
  const left = await json(`/api/parties/${code}/leave`, {
    method: "POST",
    headers: { authorization: `Bearer ${guestToken}` },
  });
  assert.equal(left.status, 200);
  await remaining;
  if (server) assert.deepEqual((await json("/api/stats")).body, { connectedListeners: 1, activeRooms: 1 });
});
