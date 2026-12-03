import { DurableObject } from "cloudflare:workers";
import {
  LIMITS,
  PartyError,
  applyFrame,
  bearerToken,
  allowsBrowserOrigin,
  socketCredentials,
  errorResponse,
  expireMembers,
  findMember,
  isExpired,
  joinParty,
  jsonResponse,
  membershipResponse,
  memberView,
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
import { shareResponse } from "./shares.mjs";

const DIRECTORY_KEY = "listen-together";
const STATS_TTL_MS = 30_000;

function allowedOrigin(request, env) {
  const origin = request.headers.get("origin");
  if (!origin) return null;
  return allowsBrowserOrigin(origin, env.ALLOWED_ORIGINS) ? origin : false;
}

function withCors(response, request, env) {
  const origin = allowedOrigin(request, env);
  if (!origin) return response;
  const headers = new Headers(response.headers);
  headers.set("access-control-allow-origin", origin);
  headers.set("access-control-allow-methods", "GET, POST, OPTIONS");
  headers.set("access-control-allow-headers", "Content-Type, Authorization");
  headers.append("vary", "Origin");
  if (response.status === 101) return new Response(null, { status: 101, headers, webSocket: response.webSocket });
  return new Response(response.body, { status: response.status, statusText: response.statusText, headers });
}

async function roomResponse(request, env, code) {
  const id = env.PARTY_ROOMS.idFromName(code);
  const room = env.PARTY_ROOMS.get(id);
  return room.fetch(request);
}

export default {
  async fetch(request, env) {
    try {
      const url = new URL(request.url);
      if (request.method === "GET") {
        const share = shareResponse(url.pathname);
        if (share) return share;
      }
      if (request.method === "GET" && url.pathname === "/api/stats") {
        const directory = env.PARTY_DIRECTORY.getByName(DIRECTORY_KEY);
        return statsResponse(await directory.listenerCounts());
      }
      if (request.method === "GET" && url.pathname === "/api/listeners") {
        const listeners = env.LIVE_LISTENERS.getByName("playing");
        return jsonResponse({ listeners: await listeners.count() }, 200, {
          "access-control-allow-origin": "*",
          "cache-control": "public, max-age=15",
        });
      }
      const cors = allowedOrigin(request, env);
      if (cors === false) return jsonResponse({ error: "origin_not_allowed", message: "This browser origin is not allowed." }, 403);
      if (request.method === "OPTIONS") return withCors(new Response(null, { status: 204 }), request, env);

      if (request.method === "GET" && url.pathname === "/ws/listeners") {
        if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
          return withCors(jsonResponse({ error: "upgrade_required" }, 426), request, env);
        }
        const ip = request.headers.get("cf-connecting-ip");
        if (ip && !(await env.LISTENER_RATE_LIMIT.limit({ key: "aveu-listeners:" + ip })).success) {
          return withCors(jsonResponse({ error: "listener_rate_limited" }, 429), request, env);
        }
        return env.LIVE_LISTENERS.getByName("playing").fetch(request);
      }
      if (request.method === "GET" && url.pathname === "/healthz") {
        return withCors(jsonResponse({ ok: true, service: "aveu Listen Together" }), request, env);
      }
      if (request.method === "GET" && url.pathname === "/api/time") {
        return withCors(jsonResponse({ serverMs: Date.now() }), request, env);
      }
      if (request.method === "POST" && url.pathname === "/api/parties") {
        const body = await readJson(request);
        const directory = env.PARTY_DIRECTORY.getByName(DIRECTORY_KEY);
        const forwarded = new Request("https://directory.internal/create", {
          method: "POST",
          headers: { "content-type": "application/json", "x-client-ip": request.headers.get("cf-connecting-ip") || "unknown" },
          body: JSON.stringify(body),
        });
        return withCors(await directory.fetch(forwarded), request, env);
      }

      const partyPath = url.pathname.match(/^\/(api\/parties|ws\/parties)\/([^/]+)(?:\/(join|preview|leave))?$/);
      if (!partyPath) return withCors(jsonResponse({ error: "not_found", message: "Route not found." }, 404), request, env);
      if (partyPath[1] === "ws/parties") {
        if (partyPath[3] || request.method !== "GET" || request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
          return withCors(jsonResponse({ error: "upgrade_required", message: "A WebSocket connection is required." }, 426), request, env);
        }
      }
      const code = normalizeCode(partyPath[2]);
      if (!validCode(code)) return withCors(jsonResponse({ error: "bad_code", message: "A party code is six letters or digits." }, 422), request, env);

      if (partyPath[1] === "ws/parties") {
        if (request.method === "GET") return withCors(await roomResponse(request, env, code), request, env);
      } else if (partyPath[3] === "join" && request.method === "POST") return withCors(await roomResponse(request, env, code), request, env);
      else if (partyPath[3] === "preview" && request.method === "GET") return withCors(await roomResponse(request, env, code), request, env);
      else if (partyPath[3] === "leave" && request.method === "POST") return withCors(await roomResponse(request, env, code), request, env);
      else if (!partyPath[3] && request.method === "GET") return withCors(await roomResponse(request, env, code), request, env);
      else return withCors(jsonResponse({ error: "not_found", message: "Route not found." }, 404), request, env);
      return withCors(jsonResponse({ error: "not_found", message: "Route not found." }, 404), request, env);
    } catch (error) {
      return withCors(errorResponse(error), request, env);
    }
  },
};

export class LiveListeners extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  fetch() {
    const [client, server] = Object.values(new WebSocketPair());
    this.ctx.acceptWebSocket(server);
    server.serializeAttachment(Date.now());
    return new Response(null, { status: 101, webSocket: client });
  }

  count() {
    const cutoff = Date.now() - 95_000;
    return this.ctx.getWebSockets().filter((socket) => {
      const lastPing = this.ctx.getWebSocketAutoResponseTimestamp(socket);
      return socket.readyState === WebSocket.OPEN &&
        (lastPing?.getTime() ?? socket.deserializeAttachment()) > cutoff;
    }).length;
  }

  webSocketMessage(socket) {
    socket.close(1008, "Expected ping");
  }

  webSocketClose(socket) {
    socket.close();
  }
}

export class PartyDirectory extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.env = env;
    this.state = { rooms: {}, createBuckets: {} };
    this.ready = ctx.blockConcurrencyWhile(async () => {
      this.state = (await ctx.storage.get("directory")) || this.state;
    });
  }

  async fetch(request) {
    await this.ready;
    if (new URL(request.url).pathname !== "/create" || request.method !== "POST") {
      return jsonResponse({ error: "not_found", message: "Route not found." }, 404);
    }
    try {
      const body = await readJson(request);
      const ip = request.headers.get("x-client-ip") || "unknown";
      const now = Date.now();
      this.state.createBuckets = Object.fromEntries(Object.entries(this.state.createBuckets)
        .filter(([, bucket]) => now - bucket.start < 60_000));
      let bucket = this.state.createBuckets[ip];
      if (!bucket || now - bucket.start >= 60_000) bucket = this.state.createBuckets[ip] = { start: now, count: 0 };
      if (bucket.count >= 2) throw new PartyError(429, "create_rate_limited", "You can create up to two parties per minute. Please try again shortly.");
      bucket.count += 1;

      this.state.rooms = Object.fromEntries(Object.entries(this.state.rooms)
        .filter(([, created]) => now - created < LIMITS.partyMaxAgeMs + LIMITS.emptyPartyTtlMs));
      if (Object.keys(this.state.rooms).length >= LIMITS.maxParties) {
        throw new PartyError(503, "party_limit", "The party service is full. Please try again shortly.");
      }
      await this.ctx.storage.put("directory", this.state);

      for (let attempt = 0; attempt < 10; attempt += 1) {
        const code = newCode();
        if (this.state.rooms[code]) continue;
        const room = this.env.PARTY_ROOMS.get(this.env.PARTY_ROOMS.idFromName(code));
        const response = await room.fetch(new Request("https://party.internal/internal/create", {
          method: "POST", headers: { "content-type": "application/json", "x-party-code": code }, body: JSON.stringify(body),
        }));
        if (response.status === 409) continue;
        if (response.ok) {
          this.state.rooms[code] = now;
          await this.ctx.storage.put("directory", this.state);
        }
        return response;
      }
      throw new PartyError(503, "code_generation_failed", "Could not find an unused party code. Please try again.");
    } catch (error) {
      return errorResponse(error);
    }
  }

  async forget(code) {
    await this.ready;
    delete this.state.rooms[code];
    await this.ctx.storage.put("directory", this.state);
  }

  async listenerCounts() {
    await this.ready;
    const now = Date.now();
    if (!this.statsSnapshot || now - this.statsSnapshot.updatedAtMs >= STATS_TTL_MS) {
      this.statsSnapshot = { updatedAtMs: now, counts: this.#readListenerCounts(now) };
    }
    return this.statsSnapshot.counts;
  }

  async #readListenerCounts(now) {
    const codes = Object.keys(this.state.rooms).filter((code) => now - this.state.rooms[code] < LIMITS.partyMaxAgeMs);
    const counts = [];
    // Cloudflare limits each request to six simultaneous outgoing connections.
    for (let i = 0; i < codes.length; i += 6) {
      const batch = codes.slice(i, i + 6).map((code) => this.env.PARTY_ROOMS.getByName(code).connectedListeners());
      counts.push(...await Promise.all(batch));
    }
    return counts;
  }
}

export class PartyRoom extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.env = env;
    this.party = null;
    this.ready = ctx.blockConcurrencyWhile(async () => {
      this.party = (await ctx.storage.get("party")) || null;
    });
    this.serial = Promise.resolve();
  }

  run(task) {
    const result = this.serial.then(task, task);
    this.serial = result.catch(() => {});
    return result;
  }

  async fetch(request) {
    await this.ready;
    return this.run(async () => {
      const path = new URL(request.url).pathname;
      try {
        if (path === "/internal/create" && request.method === "POST") return await this.create(request);
        if (!this.party) throw new PartyError(404, "no_such_party", "No party with that code.");
        const partyPath = path.match(/^\/(api\/parties|ws\/parties)\/([^/]+)(?:\/(join|preview|leave))?$/);
        if (!partyPath || normalizeCode(partyPath[2]) !== this.party.code) throw new PartyError(404, "no_such_party", "No party with that code.");
        if (partyPath[1] === "ws/parties" && request.method === "GET") return await this.connect(request);
        if (partyPath[3] === "preview" && request.method === "GET") return jsonResponse(preview(this.party));
        if (!partyPath[3] && partyPath[1] === "api/parties" && request.method === "GET") {
          findMember(this.party, bearerToken(request));
          return jsonResponse(snapshot(this.party));
        }
        if (partyPath[3] === "join" && request.method === "POST") return await this.join(request);
        if (partyPath[3] === "leave" && request.method === "POST") return await this.leave(request);
        return jsonResponse({ error: "not_found", message: "Route not found." }, 404);
      } catch (error) {
        return errorResponse(error);
      }
    });
  }

  async create(request) {
    if (this.party) return jsonResponse({ error: "code_exists", message: "This party code is already in use." }, 409);
    const body = await readJson(request);
    const code = request.headers.get("x-party-code") || "";
    if (!validCode(code)) throw new PartyError(500, "server_error", "A party code could not be assigned.");
    this.party = newParty(code, body);
    const member = joinParty(this.party, body, "");
    await this.save();
    await this.schedule();
    return membershipResponse(this.party, member, 201);
  }

  async join(request) {
    const body = await readJson(request);
    const member = joinParty(this.party, body, bearerToken(request));
    await this.save();
    this.broadcast(membersFrame(this.party));
    return membershipResponse(this.party, member);
  }

  async leave(request) {
    const member = findMember(this.party, bearerToken(request));
    removeMember(this.party, member.memberId);
    this.sendToMember(member.memberId, { type: "bye", reason: "left" });
    this.closeMember(member.memberId, 1000, "left");
    this.broadcast(membersFrame(this.party));
    await this.save();
    await this.schedule();
    return jsonResponse({ ok: true });
  }

  async connectedListeners() {
    await this.ready;
    if (!this.party || isExpired(this.party)) return 0;
    const connected = new Set(this.ctx.getWebSockets()
      .filter((socket) => socket.readyState === WebSocket.OPEN)
      .map((socket) => socket.deserializeAttachment()?.memberId));
    return this.party.members.filter((member) => connected.has(member.memberId)).length;
  }

  async connect(request) {
    if (request.headers.get("upgrade")?.toLowerCase() !== "websocket") {
      return jsonResponse({ error: "upgrade_required", message: "A WebSocket connection is required." }, 426);
    }
    const { protocol, token } = socketCredentials(request);
    const member = findMember(this.party, token);
    const pair = new WebSocketPair();
    const [client, server] = Object.values(pair);
    server.serializeAttachment({ memberId: member.memberId });
    this.ctx.acceptWebSocket(server);
    setConnected(this.party, member, true);
    this.send(server, { type: "welcome", you: memberView(member), party: snapshot(this.party), serverMs: Date.now() });
    this.broadcast(membersFrame(this.party), server);
    await this.save();
    await this.schedule();
    const headers = protocol ? { "sec-websocket-protocol": protocol } : undefined;
    return new Response(null, { status: 101, webSocket: client, headers });
  }

  webSocketMessage(socket, message) {
    return this.run(async () => {
      await this.ready;
      if (!this.party) return;
      const attachment = socket.deserializeAttachment();
      const member = this.party.members.find((candidate) => candidate.memberId === attachment?.memberId);
      if (!member) {
        this.send(socket, { type: "error", error: "bad_token", message: "This device is not a member of that party." });
        socket.close(4401, "bad token");
        return;
      }
      let frame;
      try {
        const text = typeof message === "string" ? message : new TextDecoder().decode(message);
        if (new TextEncoder().encode(text).byteLength > 16 * 1024) throw new Error("Frame too large");
        frame = JSON.parse(text);
      } catch {
        this.send(socket, { type: "error", error: "invalid_frame", message: "WebSocket frame must be valid JSON." });
        return;
      }
      const result = applyFrame(this.party, member, frame);
      if (result.direct) this.send(socket, result.direct);
      if (result.closeMemberId) {
        this.sendToMember(result.closeMemberId, { type: "bye", reason: "kicked", message: "The host removed you from this party." });
        this.closeMember(result.closeMemberId, 4403, "kicked");
      }
      for (const outgoing of result.frames || []) this.broadcast(outgoing);
      await this.save();
      await this.schedule();
    });
  }

  webSocketClose(socket, code, reason) {
    return this.run(async () => {
      await this.ready;
      if (!this.party) return;
      const memberId = socket.deserializeAttachment()?.memberId;
      if (!memberId || !this.party.members.some((member) => member.memberId === memberId)) return;
      const stillConnected = this.ctx.getWebSockets().some((candidate) => candidate !== socket && candidate.deserializeAttachment()?.memberId === memberId);
      if (!stillConnected) {
        const member = this.party.members.find((candidate) => candidate.memberId === memberId);
        setConnected(this.party, member, false);
        this.broadcast(membersFrame(this.party));
        await this.save();
        await this.schedule();
      }
      try { socket.close(code, reason); } catch {}
    });
  }

  webSocketError(socket) {
    try { socket.close(1011, "socket error"); } catch {}
  }

  async alarm() {
    await this.ready;
    await this.run(async () => {
      if (!this.party) return;
      const now = Date.now();
      const expired = expireMembers(this.party, now);
      if (expired.length) this.broadcast(membersFrame(this.party, now));
      if (isExpired(this.party, now)) {
        const directory = this.env.PARTY_DIRECTORY.getByName(DIRECTORY_KEY);
        await directory.forget(this.party.code);
        this.party = null;
        await this.ctx.storage.delete("party");
        await this.ctx.storage.deleteAlarm();
        return;
      }
      if (this.ctx.getWebSockets().length) this.broadcast({ type: "state", playback: snapshot(this.party, now).playback, serverMs: now });
      await this.save();
      await this.schedule(now);
    });
  }

  send(socket, value) {
    try { socket.send(JSON.stringify(value)); } catch {}
  }

  broadcast(value, except = null) {
    for (const socket of this.ctx.getWebSockets()) if (socket !== except) this.send(socket, value);
  }

  sendToMember(memberId, value) {
    for (const socket of this.ctx.getWebSockets()) {
      if (socket.deserializeAttachment()?.memberId === memberId) this.send(socket, value);
    }
  }

  closeMember(memberId, code, reason) {
    for (const socket of this.ctx.getWebSockets()) {
      if (socket.deserializeAttachment()?.memberId === memberId) {
        try { socket.close(code, reason); } catch {}
      }
    }
  }

  async save() {
    if (this.party) await this.ctx.storage.put("party", this.party);
  }

  async schedule(now = Date.now()) {
    if (!this.party) return;
    const times = [];
    const sockets = this.ctx.getWebSockets();
    if (sockets.length) times.push(now + LIMITS.heartbeatMs);
    for (const member of this.party.members) {
      if (!member.connected) times.push(member.lastSeenMs + LIMITS.disconnectGraceMs + 1);
    }
    if (this.party.emptySinceMs !== null && this.party.emptySinceMs !== undefined) times.push(this.party.emptySinceMs + LIMITS.emptyPartyTtlMs + 1);
    times.push(this.party.createdAtMs + LIMITS.partyMaxAgeMs + 1);
    await this.ctx.storage.setAlarm(Math.max(now + 1000, Math.min(...times)));
  }
}
