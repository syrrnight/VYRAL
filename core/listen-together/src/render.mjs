import { createServer } from "node:http";
import { WebSocketServer } from "ws";
import {
  LIMITS,
  PartyError,
  applyFrame,
  bearerToken,
  allowsBrowserOrigin,
  socketCredentials,
  SOCKET_PROTOCOL,
  errorResponse,
  expireMembers,
  findMember,
  isExpired,
  joinParty,
  jsonResponse,
  memberView,
  membershipResponse,
  membersFrame,
  newCode,
  newParty,
  normalizeCode,
  preview,
  readJson,
  removeMember,
  setConnected,
  snapshot,
  statsResponse,
  validCode,
} from "./core.mjs";

const rooms = new Map();
const createBuckets = new Map();
const allowedOrigins = process.env.ALLOWED_ORIGINS;

function sendJson(response, value, status = 200) {
  response.writeHead(status, { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" });
  response.end(JSON.stringify(value));
}

async function sendResponse(response, result) {
  const headers = Object.fromEntries(result.headers.entries());
  response.writeHead(result.status, headers);
  response.end(await result.text());
}

function send(socket, value) {
  if (socket.readyState === socket.OPEN) socket.send(JSON.stringify(value));
}

function broadcast(room, value, except = null) {
  for (const sockets of room.sockets.values()) for (const socket of sockets) if (socket !== except) send(socket, value);
}

function sendToMember(room, memberId, value) {
  for (const socket of room.sockets.get(memberId) || []) send(socket, value);
}

function closeMember(room, memberId, code, reason) {
  for (const socket of room.sockets.get(memberId) || []) socket.close(code, reason);
}

function routeParty(method, path) {
  const match = path.match(/^\/(api\/parties|ws\/parties)\/([^/]+)(?:\/(join|preview|leave))?$/);
  if (!match) return null;
  const code = normalizeCode(match[2]);
  if (!validCode(code)) throw new PartyError(422, "bad_code", "A party code is six letters or digits.");
  if (match[1] === "ws/parties") {
    if (method !== "GET" || match[3]) throw new PartyError(404, "not_found", "Route not found.");
    return { code, action: "socket" };
  }
  if (match[3] === "join" && method === "POST") return { code, action: "join" };
  if (match[3] === "preview" && method === "GET") return { code, action: "preview" };
  if (match[3] === "leave" && method === "POST") return { code, action: "leave" };
  if (!match[3] && method === "GET") return { code, action: "snapshot" };
  throw new PartyError(404, "not_found", "Route not found.");
}

function identify(request, room) {
  return findMember(room.party, request.headers.authorization?.match(/^Bearer\s+(.+)$/i)?.[1]?.trim() || "");
}

const server = createServer(async (request, response) => {
  try {
    const url = new URL(request.url || "/", `http://${request.headers.host || "localhost"}`);
    if (request.method === "GET" && url.pathname === "/api/stats") {
      const now = Date.now();
      const listenerCounts = [];
      for (const { party, sockets } of rooms.values()) {
        if (isExpired(party, now)) continue;
        listenerCounts.push(party.members.filter(({ memberId }) =>
          Array.from(sockets.get(memberId) || []).some((socket) => socket.readyState === socket.OPEN)).length);
      }
      await sendResponse(response, statsResponse(listenerCounts));
      return;
    }
    const origin = request.headers.origin;
    if (!allowsBrowserOrigin(origin, allowedOrigins)) throw new PartyError(403, "origin_not_allowed", "This browser origin is not allowed.");
    if (origin) {
      response.setHeader("access-control-allow-origin", origin);
      response.setHeader("vary", "Origin");
      response.setHeader("access-control-allow-methods", "GET, POST, OPTIONS");
      response.setHeader("access-control-allow-headers", "Content-Type, Authorization");
    }
    if (request.method === "OPTIONS") { response.writeHead(204); response.end(); return; }
    if (request.method === "GET" && url.pathname === "/healthz") { sendJson(response, { ok: true, service: "aveu Listen Together" }); return; }
    if (request.method === "GET" && url.pathname === "/api/time") { sendJson(response, { serverMs: Date.now() }); return; }

    if (request.method === "POST" && url.pathname === "/api/parties") {
      const body = await readJson(new Request(url, { method: "POST", headers: request.headers, body: await readNodeBody(request) }));
      const now = Date.now();
      for (const [ip, bucket] of createBuckets) if (now - bucket.start >= 60_000) createBuckets.delete(ip);
      const ip = request.headers["x-forwarded-for"]?.split(",").at(-1)?.trim() || request.socket.remoteAddress || "unknown";
      let bucket = createBuckets.get(ip);
      if (!bucket || now - bucket.start >= 60_000) { bucket = { start: now, count: 0 }; createBuckets.set(ip, bucket); }
      if (bucket.count >= 2) throw new PartyError(429, "create_rate_limited", "You can create up to two parties per minute. Please try again shortly.");
      bucket.count += 1;
      if (rooms.size >= LIMITS.maxParties) throw new PartyError(503, "party_limit", "The party service is full. Please try again shortly.");
      let code;
      for (let attempt = 0; attempt < 10; attempt += 1) {
        const candidate = newCode();
        if (!rooms.has(candidate)) { code = candidate; break; }
      }
      if (!code) throw new PartyError(503, "code_generation_failed", "Could not find an unused party code. Please try again.");
      const party = newParty(code, body, now);
      const you = joinParty(party, body, "", now);
      const room = { party, sockets: new Map() };
      rooms.set(code, room);
      await sendResponse(response, membershipResponse(party, you, 201, now));
      return;
    }

    const route = routeParty(request.method || "GET", url.pathname);
    if (!route) throw new PartyError(404, "not_found", "Route not found.");
    if (route.action === "socket") {
      if (request.headers.upgrade?.toLowerCase() !== "websocket") throw new PartyError(426, "upgrade_required", "A WebSocket connection is required.");
      const room = rooms.get(route.code);
      if (!room) throw new PartyError(404, "no_such_party", "No party with that code.");
      identify(request, room);
      return;
    }
    const room = rooms.get(route.code);
    if (!room) throw new PartyError(404, "no_such_party", "No party with that code.");
    if (route.action === "preview") { sendJson(response, preview(room.party)); return; }
    if (route.action === "snapshot") { identify(request, room); sendJson(response, snapshot(room.party)); return; }
    if (route.action === "join") {
      const body = await readJson(new Request(url, { method: "POST", headers: request.headers, body: await readNodeBody(request) }));
      const member = joinParty(room.party, body, bearerToken(new Request(url, { headers: request.headers })));
      broadcast(room, membersFrame(room.party));
      await sendResponse(response, membershipResponse(room.party, member));
      return;
    }
    const member = identify(request, room);
    removeMember(room.party, member.memberId);
    sendToMember(room, member.memberId, { type: "bye", reason: "left" });
    closeMember(room, member.memberId, 1000, "left");
    broadcast(room, membersFrame(room.party));
    sendJson(response, { ok: true });
  } catch (error) {
    await sendResponse(response, errorResponse(error));
  }
});

async function readNodeBody(request, maxBytes = 16 * 1024) {
  const parts = [];
  let size = 0;
  for await (const part of request) {
    size += part.length;
    if (size > maxBytes) throw new PartyError(413, "body_too_large", "Request body is too large.");
    parts.push(part);
  }
  return Buffer.concat(parts);
}

const sockets = new WebSocketServer({
  noServer: true,
  maxPayload: 16 * 1024,
  perMessageDeflate: false,
  handleProtocols: (protocols) => protocols.has(SOCKET_PROTOCOL) ? SOCKET_PROTOCOL : false,
});

server.on("upgrade", (request, socket, head) => {
  try {
    const url = new URL(request.url || "/", `http://${request.headers.host || "localhost"}`);
    if (!allowsBrowserOrigin(request.headers.origin, allowedOrigins)) throw new PartyError(403, "origin_not_allowed", "This browser origin is not allowed.");
    const route = routeParty("GET", url.pathname);
    if (!route || route.action !== "socket") throw new PartyError(404, "not_found", "Route not found.");
    const room = rooms.get(route.code);
    if (!room) throw new PartyError(404, "no_such_party", "No party with that code.");
    const { token } = socketCredentials(new Request(url, { headers: request.headers }));
    const member = findMember(room.party, token);
    sockets.handleUpgrade(request, socket, head, (ws) => {
      ws.memberId = member.memberId;
      const memberSockets = room.sockets.get(member.memberId) || new Set();
      memberSockets.add(ws);
      room.sockets.set(member.memberId, memberSockets);
      setConnected(room.party, member, true);
      send(ws, { type: "welcome", you: memberView(member), party: snapshot(room.party), serverMs: Date.now() });
      broadcast(room, membersFrame(room.party), ws);
      ws.on("message", (raw) => {
        let frame;
        try { frame = JSON.parse(raw.toString()); } catch { send(ws, { type: "error", error: "invalid_frame", message: "WebSocket frame must be valid JSON." }); return; }
        const current = room.party.members.find((candidate) => candidate.memberId === ws.memberId);
        if (!current) { ws.close(4401, "bad token"); return; }
        const result = applyFrame(room.party, current, frame);
        if (result.direct) send(ws, result.direct);
        if (result.closeMemberId) {
          sendToMember(room, result.closeMemberId, { type: "bye", reason: "kicked", message: "The host removed you from this party." });
          closeMember(room, result.closeMemberId, 4403, "kicked");
        }
        for (const outgoing of result.frames || []) broadcast(room, outgoing);
      });
      ws.on("close", () => {
        const currentSockets = room.sockets.get(ws.memberId);
        currentSockets?.delete(ws);
        if (currentSockets?.size === 0) room.sockets.delete(ws.memberId);
        const current = room.party.members.find((candidate) => candidate.memberId === ws.memberId);
        if (current && !room.sockets.has(ws.memberId)) {
          setConnected(room.party, current, false);
          broadcast(room, membersFrame(room.party));
        }
      });
    });
  } catch (error) {
    socket.write(`HTTP/1.1 ${error.status || 400} Error\r\nConnection: close\r\n\r\n${error.message || "Bad request"}`);
    socket.destroy();
  }
});

setInterval(() => {
  const now = Date.now();
  for (const [code, room] of rooms) {
    const expired = expireMembers(room.party, now);
    if (expired.length) broadcast(room, membersFrame(room.party, now));
    if (isExpired(room.party, now)) { rooms.delete(code); continue; }
    if (room.sockets.size) broadcast(room, { type: "state", playback: snapshot(room.party, now).playback, serverMs: now });
  }
}, LIMITS.heartbeatMs).unref();

const port = Number(process.env.PORT || 8000);
server.listen(port, "0.0.0.0", () => console.log(`aveu Listen Together backup listening on ${port}`));

export { server, rooms };
