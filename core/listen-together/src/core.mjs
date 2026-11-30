export const LIMITS = Object.freeze({
  maxMembers: 5,
  maxParties: 50,
  maxUpcoming: 25,
  playLeadMs: 350,
  heartbeatMs: 5000,
  disconnectGraceMs: 45_000,
  emptyPartyTtlMs: 120_000,
  partyMaxAgeMs: 12 * 60 * 60 * 1000,
  frameRatePerSecond: 30,
  controlRatePerSecond: 25,
});

const ALPHABET = "0123456789ABCDEFGHJKMNPQRSTUVWXYZ";
const CONTROL_ACTIONS = new Set([
  "play", "pause", "seek", "setTrack", "setQueue", "queueAdd", "queueRemove",
  "queueClear", "queueMove", "next", "previous", "setAutoplay",
]);
const QUEUE_ACTIONS = new Set(["setQueue", "queueAdd", "queueRemove", "queueClear", "queueMove"]);

export class PartyError extends Error {
  constructor(status, code, message) {
    super(message);
    this.status = status;
    this.code = code;
  }
}

export function jsonResponse(body, status = 200, headers = {}) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json; charset=utf-8", ...headers },
  });
}

export function statsResponse(listenerCounts) {
  return jsonResponse({
    connectedListeners: listenerCounts.reduce((total, count) => total + count, 0),
    activeRooms: listenerCounts.filter((count) => count > 0).length,
  }, 200, { "access-control-allow-origin": "*", "cache-control": "public, max-age=30" });
}

export function errorResponse(error) {
  const e = error instanceof PartyError ? error : new PartyError(500, "server_error", "The party server could not complete that request.");
  return jsonResponse({ error: e.code, message: e.message }, e.status);
}

export async function readJson(request, maxBytes = 16 * 1024) {
  const length = Number(request.headers.get("content-length") || 0);
  if (length > maxBytes) throw new PartyError(413, "body_too_large", "Request body is too large.");
  const text = await request.text();
  if (new TextEncoder().encode(text).byteLength > maxBytes) throw new PartyError(413, "body_too_large", "Request body is too large.");
  try {
    const value = JSON.parse(text);
    if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error("Expected an object.");
    return value;
  } catch {
    throw new PartyError(400, "invalid_json", "Request body must be a JSON object.");
  }
}

export function normalizeCode(value) {
  return String(value ?? "").trim().toUpperCase().replace(/[^A-Z0-9]/g, "")
    .replaceAll("I", "1").replaceAll("L", "1").replaceAll("O", "0");
}

export function validCode(code) {
  return code.length === 6 && [...code].every((char) => ALPHABET.includes(char));
}

export function newCode() {
  let code = "";
  const ceiling = 256 - (256 % ALPHABET.length);
  while (code.length < 6) {
    const bytes = crypto.getRandomValues(new Uint8Array(12));
    for (const byte of bytes) {
      if (byte >= ceiling) continue;
      code += ALPHABET[byte % ALPHABET.length];
      if (code.length === 6) break;
    }
  }
  return code;
}

function randomHex(length) {
  const bytes = crypto.getRandomValues(new Uint8Array(length));
  return [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");
}

function randomToken() {
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  return btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
}

function secureEqual(left, right) {
  if (typeof left !== "string" || typeof right !== "string" || left.length !== right.length) return false;
  let difference = 0;
  for (let i = 0; i < left.length; i += 1) difference |= left.charCodeAt(i) ^ right.charCodeAt(i);
  return difference === 0;
}

export function bearerToken(request) {
  const value = request.headers.get("authorization") || "";
  return value.match(/^Bearer\s+(.+)$/i)?.[1]?.trim() || "";
}

export const SOCKET_PROTOCOL = "aveu.v1";

export function socketCredentials(request) {
  const protocols = (request.headers.get("sec-websocket-protocol") || "").split(",").map((value) => value.trim());
  const protocol = protocols.includes(SOCKET_PROTOCOL) ? SOCKET_PROTOCOL : undefined;
  const browserToken = protocol
    ? protocols.map((value) => /^aveu\.token\.([A-Za-z0-9_-]{43})$/.exec(value)?.[1]).find(Boolean)
    : undefined;
  return { protocol, token: bearerToken(request) || browserToken || "" };
}

export function allowsBrowserOrigin(origin, configuredOrigins) {
  if (!origin) return true;
  const configured = String(configuredOrigins || "").split(",").map((value) => value.trim()).filter(Boolean);
  if (configured.length) return configured.includes(origin);
  try {
    const url = new URL(origin);
    return url.origin === origin && (url.protocol === "https:" ||
      (url.protocol === "http:" && ["localhost", "127.0.0.1", "[::1]"].includes(url.hostname)));
  } catch {
    return false;
  }
}

export function validateIdentity(input) {
  const userId = String(input.userId ?? "").trim();
  const deviceId = String(input.deviceId ?? "").trim();
  const displayName = String(input.displayName ?? "").trim();
  if (!userId || userId.length > 128) throw new PartyError(422, "validation_error", "userId must be between 1 and 128 characters.");
  if (!deviceId || deviceId.length > 128) throw new PartyError(422, "validation_error", "deviceId must be between 1 and 128 characters.");
  if (!displayName || displayName.length > 80) throw new PartyError(422, "validation_error", "displayName must be between 1 and 80 characters.");
  let avatarUrl = input.avatarUrl == null ? null : String(input.avatarUrl).trim();
  if (avatarUrl === "") avatarUrl = null;
  if (avatarUrl) {
    if (avatarUrl.length > 1000) throw new PartyError(422, "validation_error", "avatarUrl must not exceed 1000 characters.");
    let parsed;
    try { parsed = new URL(avatarUrl); } catch { throw new PartyError(422, "validation_error", "avatarUrl must be an http(s) URL."); }
    if (parsed.protocol !== "https:" && parsed.protocol !== "http:") throw new PartyError(422, "validation_error", "avatarUrl must be an http(s) URL.");
  }
  return { userId, deviceId, displayName, avatarUrl };
}

export function newParty(code, options = {}, now = Date.now()) {
  const requestedSize = Number(options.maxMembers ?? LIMITS.maxMembers);
  if (!Number.isInteger(requestedSize) || requestedSize < 2 || requestedSize > 10) {
    throw new PartyError(422, "invalid_capacity", "Party size must be between 2 and 10.");
  }
  return {
    code,
    createdAtMs: now,
    touchedAtMs: now,
    emptySinceMs: now,
    maxMembers: requestedSize,
    hostOnlyControl: false,
    members: [],
    playback: {
      seq: 0,
      track: null,
      queueSeq: 0,
      queueIndex: -1,
      queue: [],
      isPlaying: false,
      positionMs: 0,
      anchorMs: now,
      updatedBy: null,
      updatedAtMs: now,
      startedBy: null,
      startedByName: null,
      autoplayEnabled: options.autoplayEnabled === true,
    },
  };
}

export function memberView(member) {
  return {
    memberId: member.memberId,
    userId: member.userId,
    displayName: member.displayName,
    avatarUrl: member.avatarUrl,
    isHost: member.isHost,
    connected: member.connected,
    joinedAtMs: member.joinedAtMs,
    lastSeenMs: member.lastSeenMs,
  };
}

function orderedMembers(state) {
  return [...state.members].sort((a, b) => a.joinedAtMs - b.joinedAtMs);
}

export function joinParty(state, input, rejoinToken = "", now = Date.now()) {
  const identity = validateIdentity(input);
  const existing = state.members.find((member) => member.deviceId === identity.deviceId);
  if (existing) {
    if (!secureEqual(existing.token, rejoinToken)) {
      throw new PartyError(401, "rejoin_denied", "This device is already in that party. Rejoin from the app it was joined from.");
    }
    Object.assign(existing, identity, { lastSeenMs: now });
    state.touchedAtMs = now;
    return existing;
  }
  if (state.members.length >= state.maxMembers) {
    throw new PartyError(409, "party_full", `This party is full (${state.maxMembers} devices).`);
  }
  const member = {
    memberId: randomHex(8),
    ...identity,
    token: randomToken(),
    isHost: state.members.length === 0,
    connected: false,
    joinedAtMs: now,
    lastSeenMs: now,
    frameTokens: LIMITS.frameRatePerSecond,
    frameAtMs: now,
    controlTokens: LIMITS.controlRatePerSecond,
    controlAtMs: now,
  };
  state.members.push(member);
  state.touchedAtMs = now;
  return member;
}

export function findMember(state, token) {
  if (!token) throw new PartyError(401, "unauthorized", "Missing bearer token.");
  const member = state.members.find((candidate) => secureEqual(candidate.token, token));
  if (!member) throw new PartyError(401, "bad_token", "This device is not a member of that party.");
  return member;
}

export function snapshot(state, now = Date.now()) {
  const p = state.playback;
  const effectivePositionMs = positionAt(p, now);
  return {
    code: state.code,
    createdAtMs: state.createdAtMs,
    maxMembers: state.maxMembers,
    hostOnlyControl: state.hostOnlyControl,
    members: orderedMembers(state).map(memberView),
    playback: {
      seq: p.seq,
      track: p.track,
      queueSeq: p.queueSeq,
      queueLength: p.queue.length,
      queueIndex: p.queueIndex,
      isPlaying: p.isPlaying,
      positionMs: p.positionMs,
      anchorMs: p.anchorMs,
      effectivePositionMs,
      updatedBy: p.updatedBy,
      startedBy: p.startedBy,
      startedByName: p.startedByName,
      autoplayEnabled: p.autoplayEnabled,
      updatedAtMs: p.updatedAtMs,
    },
    queue: queueView(state),
    serverMs: now,
  };
}

export function preview(state) {
  const members = orderedMembers(state);
  return {
    code: state.code,
    hostName: members.find((member) => member.isHost)?.displayName || "",
    memberCount: members.length,
    maxMembers: state.maxMembers,
    isFull: members.length >= state.maxMembers,
    members: members.map((member) => ({ displayName: member.displayName, avatarUrl: member.avatarUrl, isHost: member.isHost })),
  };
}

export function queueView(state) {
  return { seq: state.playback.queueSeq, index: state.playback.queueIndex, items: state.playback.queue };
}

export function membersFrame(state, now = Date.now()) {
  return { type: "members", members: orderedMembers(state).map(memberView), maxMembers: state.maxMembers, hostOnlyControl: state.hostOnlyControl, serverMs: now };
}

function positionAt(playback, now) {
  if (!playback.isPlaying) return playback.positionMs;
  const pos = playback.positionMs + Math.max(0, now - playback.anchorMs);
  const duration = playback.track?.durationMs;
  return Number.isFinite(duration) && duration > 0 ? Math.min(pos, duration) : pos;
}

function stateFrame(state, now) {
  return { type: "state", playback: snapshotPlayback(state, now), serverMs: now };
}

function snapshotPlayback(state, now) {
  const { queue, ...p } = state.playback;
  return { ...p, queueLength: queue.length, effectivePositionMs: positionAt(state.playback, now) };
}

function queueFrame(state, now) {
  return { type: "queue", queue: queueView(state), serverMs: now };
}

function touchPlayback(state, member, now) {
  state.playback.seq += 1;
  state.playback.updatedBy = member.memberId;
  state.playback.updatedAtMs = now;
  state.touchedAtMs = now;
}

function touchQueue(state, member, now) {
  state.playback.queueSeq += 1;
  state.playback.updatedBy = member.memberId;
  state.playback.updatedAtMs = now;
  state.touchedAtMs = now;
}

function nearestIndex(queue, videoId, around) {
  if (queue[around + 1]?.videoId === videoId) return around + 1;
  if (queue[around - 1]?.videoId === videoId) return around - 1;
  let best = -1;
  let distance = Infinity;
  queue.forEach((item, index) => {
    if (item.videoId !== videoId) return;
    const d = index >= around ? index - around : (around - index) * 2 + 1;
    if (d < distance) { best = index; distance = d; }
  });
  return best;
}

function cleanTrack(raw) {
  if (!raw || typeof raw.videoId !== "string" || !raw.videoId.trim()) return null;
  return {
    videoId: raw.videoId.slice(0, 128),
    title: typeof raw.title === "string" ? raw.title.slice(0, 300) : "",
    artist: typeof raw.artist === "string" ? raw.artist.slice(0, 300) : "",
    ...(typeof raw.thumbnailUrl === "string" && raw.thumbnailUrl ? { thumbnailUrl: raw.thumbnailUrl.slice(0, 1000) } : {}),
    ...(Number.isFinite(raw.durationMs) && raw.durationMs > 0 ? { durationMs: Math.trunc(raw.durationMs) } : {}),
    fromAutoplay: raw.fromAutoplay === true,
  };
}

function cleanQueue(raw) {
  return Array.isArray(raw) ? raw.map(cleanTrack).filter(Boolean).slice(0, LIMITS.maxUpcoming + 1) : [];
}

function setTrack(state, member, track, positionMs, isPlaying, queueIndex, now) {
  const p = state.playback;
  p.track = track;
  p.positionMs = Math.max(0, Number(positionMs) || 0);
  p.isPlaying = isPlaying && track !== null;
  p.anchorMs = now + (p.isPlaying ? LIMITS.playLeadMs : 0);
  if (Number.isInteger(queueIndex) && queueIndex >= 0 && queueIndex < p.queue.length && p.queue[queueIndex].videoId === track?.videoId) {
    p.queueIndex = queueIndex;
  } else if (track) {
    p.queueIndex = nearestIndex(p.queue, track.videoId, p.queueIndex);
  } else if (Number.isInteger(queueIndex)) {
    p.queueIndex = queueIndex;
  }
  p.startedBy = member.memberId;
  p.startedByName = member.displayName;
  touchPlayback(state, member, now);
}

function setQueue(state, member, queue, index, now) {
  const p = state.playback;
  let qIndex = index;
  if (p.track && (qIndex < 0 || qIndex >= queue.length || queue[qIndex].videoId !== p.track.videoId)) {
    qIndex = nearestIndex(queue, p.track.videoId, qIndex);
  }
  if (qIndex >= 0 && qIndex < queue.length) {
    p.queue = [...queue.slice(0, qIndex + 1), ...queue.slice(qIndex + 1, qIndex + 1 + LIMITS.maxUpcoming)];
    p.queueIndex = qIndex;
  } else {
    p.queue = queue.slice(0, LIMITS.maxUpcoming + 1);
    p.queueIndex = qIndex >= 0 && qIndex < p.queue.length ? qIndex : -1;
  }
  touchQueue(state, member, now);
}

function actionError(code, message) {
  return { error: code, message };
}

function activity(member, action, frame, now) {
  let detail = action;
  const title = frame.track?.title;
  if (action === "setTrack" && title) detail = `Changed the song to “${title}”`;
  else if (action === "queueAdd") {
    const tracks = frame.tracks || (frame.track ? [frame.track] : []);
    if (tracks.length && tracks[0]?.title) detail = `Added “${tracks[0].title}”${tracks.length > 1 ? ` and ${tracks.length - 1} more` : ""} to the queue`;
  } else if (action === "setQueue" && Array.isArray(frame.queue)) detail = `Replaced the queue with ${frame.queue.length} tracks`;
  else if (action === "queueRemove") detail = "Removed a track from the queue";
  else if (action === "queueClear") detail = "Cleared upcoming tracks";
  else if (action === "queueMove") detail = "Reordered the upcoming queue";
  else if (action === "next") detail = "Skipped to the next song";
  else if (action === "previous") detail = "Went back to the previous song";
  else if (action === "play") detail = "Started playback";
  else if (action === "pause") detail = "Paused playback";
  else if (action === "seek") detail = "Changed the playback position";
  else if (action === "kick") detail = "Removed a listener from the party";
  else if (action === "setMaxMembers") detail = "Changed the party size";
  else if (action === "setAutoplay") detail = "Changed AutoPlay";
  return { type: "activity", action, by: member.displayName, atMs: now, detail };
}

function spend(member, kind, now, rate) {
  const tokensKey = `${kind}Tokens`;
  const atKey = `${kind}AtMs`;
  member[tokensKey] = Math.min(rate, member[tokensKey] + Math.max(0, now - member[atKey]) * rate / 1000);
  member[atKey] = now;
  if (member[tokensKey] < 1) return false;
  member[tokensKey] -= 1;
  return true;
}

export function applyFrame(state, member, frame, now = Date.now()) {
  if (!frame || typeof frame.type !== "string") return { frames: [] };
  if (!spend(member, "frame", now, LIMITS.frameRatePerSecond)) {
    return { direct: { type: "error", error: "rate_limited", message: "Too many messages at once." } };
  }
  member.lastSeenMs = now;
  if (frame.type === "ping") return { direct: { type: "pong", clientMs: frame.clientMs, serverMs: now } };
  if (frame.type === "sync") return { direct: stateFrame(state, now) };
  if (frame.type === "syncQueue") return { direct: queueFrame(state, now) };
  if (frame.type === "report") return { frames: [] };
  if (frame.type !== "control") return { frames: [] };
  if (!spend(member, "control", now, LIMITS.controlRatePerSecond)) {
    return { direct: { type: "error", error: "rate_limited", message: "Too many controls at once." } };
  }

  const action = String(frame.action || "");
  if (CONTROL_ACTIONS.has(action) && state.hostOnlyControl && !member.isHost) {
    return { direct: { type: "error", error: "host_only", message: "Only the host can control the music in this party." } };
  }
  const p = state.playback;
  const position = Number.isFinite(frame.positionMs) ? Math.trunc(frame.positionMs) : null;
  let success = true;
  let failure = null;
  let closeMemberId = null;
  const queueSeqBefore = p.queueSeq;

  switch (action) {
    case "play":
      p.positionMs = Math.max(0, position ?? positionAt(p, now)); p.isPlaying = true; p.anchorMs = now + LIMITS.playLeadMs; touchPlayback(state, member, now); break;
    case "pause":
      p.positionMs = Math.max(0, position ?? positionAt(p, now)); p.isPlaying = false; p.anchorMs = now; touchPlayback(state, member, now); break;
    case "seek":
      if (position === null) failure = actionError("missing_position", "seek requires positionMs");
      else { p.positionMs = Math.max(0, position); p.anchorMs = now + (p.isPlaying ? LIMITS.playLeadMs : 0); touchPlayback(state, member, now); }
      break;
    case "setTrack": {
      const track = cleanTrack(frame.track);
      if (!track) failure = actionError("invalid_track", "Track must include videoId");
      else setTrack(state, member, track, position ?? 0, frame.isPlaying !== false, Number.isInteger(frame.queueIndex) ? frame.queueIndex : null, now);
      break;
    }
    case "setQueue": {
      const queue = cleanQueue(frame.queue);
      setQueue(state, member, queue, Number.isInteger(frame.queueIndex) ? frame.queueIndex : -1, now);
      break;
    }
    case "queueAdd": {
      const incoming = Array.isArray(frame.tracks) ? frame.tracks.map(cleanTrack).filter(Boolean) : [cleanTrack(frame.track)].filter(Boolean);
      const upcoming = p.queue.slice(Math.max(0, p.queueIndex + 1));
      const seenAutoplay = new Set(upcoming.map((track) => track.videoId));
      const added = [];
      for (const track of incoming) {
        if (track.fromAutoplay && seenAutoplay.has(track.videoId)) continue;
        if (track.fromAutoplay) seenAutoplay.add(track.videoId);
        added.push(track);
      }
      const slots = LIMITS.maxUpcoming - upcoming.length;
      if (slots <= 0) failure = actionError("queue_full", `Queue is full (maximum ${LIMITS.maxUpcoming} upcoming songs).`);
      else if (added.length === 0 && incoming.length > 0) break;
      else if (added.length === 0) failure = actionError("no_tracks", "Could not add track to queue.");
      else {
        const bounded = added.slice(0, slots);
        const insertAt = frame.playNext && p.queueIndex >= 0 ? p.queueIndex + 1 : p.queue.length;
        p.queue.splice(insertAt, 0, ...bounded);
        touchQueue(state, member, now);
      }
      break;
    }
    case "queueRemove": {
      let videoId = typeof frame.videoId === "string" ? frame.videoId : "";
      if (!videoId && Number.isInteger(frame.index)) videoId = p.queue[frame.index]?.videoId || "";
      const match = p.queue.findIndex((track) => track.videoId === videoId);
      if (!videoId) failure = actionError("missing_track", "queueRemove requires videoId or index");
      else if (match < 0 || match === p.queueIndex) failure = actionError("not_found", "Track is not in the upcoming queue");
      else { p.queue.splice(match, 1); if (p.queueIndex > match) p.queueIndex -= 1; touchQueue(state, member, now); }
      break;
    }
    case "queueClear": {
      if (p.queueIndex >= 0) {
        if (p.queue.length <= p.queueIndex + 1) failure = actionError("no_upcoming", "No upcoming tracks to clear");
        else { p.queue = p.queue.slice(0, p.queueIndex + 1); touchQueue(state, member, now); }
      } else if (!p.queue.length) failure = actionError("no_upcoming", "No upcoming tracks to clear");
      else { p.queue = []; touchQueue(state, member, now); }
      break;
    }
    case "queueMove": {
      const from = Number.isInteger(frame.fromIndex) ? frame.fromIndex : -1;
      const to = Number.isInteger(frame.toIndex) ? frame.toIndex : -1;
      let source = from;
      if (typeof frame.videoId === "string" && frame.videoId) source = p.queue.findIndex((track) => track.videoId === frame.videoId);
      if (source < 0 || source >= p.queue.length || to < 0 || to >= p.queue.length || source <= p.queueIndex || to <= p.queueIndex) {
        failure = actionError("invalid_move", "Invalid queue move indices");
      } else if (source !== to) { const [item] = p.queue.splice(source, 1); p.queue.splice(to, 0, item); touchQueue(state, member, now); }
      break;
    }
    case "next":
    case "previous": {
      const target = p.queueIndex + (action === "next" ? 1 : -1);
      if (target < 0 || target >= p.queue.length) failure = actionError(action === "next" ? "end_of_queue" : "start_of_queue", action === "next" ? "Already at the end of the queue." : "Already at the beginning of the queue.");
      else setTrack(state, member, p.queue[target], 0, true, target, now);
      break;
    }
    case "setMaxMembers": {
      const size = Number(frame.maxMembers);
      if (!member.isHost) failure = actionError("host_only", "Only the host can change the party size.");
      else if (!Number.isInteger(size) || size < 2 || size > 10) failure = actionError("invalid_capacity", "Choose a party size between 2 and 10.");
      else if (size < state.members.length) failure = actionError("party_too_small", "Party size cannot be smaller than the current member count.");
      else state.maxMembers = size;
      break;
    }
    case "setAutoplay":
      if (typeof frame.enabled !== "boolean") failure = actionError("invalid_autoplay", "AutoPlay must be enabled or disabled.");
      else if (p.autoplayEnabled !== frame.enabled) { p.autoplayEnabled = frame.enabled; p.updatedBy = member.memberId; p.updatedAtMs = now; state.touchedAtMs = now; }
      break;
    case "setHostOnlyControl":
      if (!member.isHost) failure = actionError("host_only", "Only the host can change who controls the music.");
      else if (typeof frame.enabled !== "boolean") failure = actionError("invalid_control_policy", "Host-only control must be enabled or disabled.");
      else state.hostOnlyControl = frame.enabled;
      break;
    case "kick": {
      const target = state.members.find((candidate) => candidate.memberId === frame.memberId);
      if (!member.isHost) failure = actionError("host_only", "Only the host can remove listeners.");
      else if (!target || target.memberId === member.memberId) failure = actionError("invalid_member", "Choose another listener to remove.");
      else { removeMember(state, target.memberId, now); closeMemberId = target.memberId; }
      break;
    }
    default:
      success = false;
      failure = actionError("unknown_action", `Unknown control action '${action}'`);
  }

  if (failure) return { direct: { type: "error", ...failure } };
  if (!success) return { frames: [] };
  const frames = [];
  if (p.queueSeq !== queueSeqBefore) frames.push(queueFrame(state, now));
  frames.push(stateFrame(state, now));
  if (["kick", "setMaxMembers", "setHostOnlyControl"].includes(action)) frames.push(membersFrame(state, now));
  frames.push(activity(member, action, frame, now));
  return { frames, ...(closeMemberId ? { closeMemberId } : {}) };
}

export function setConnected(state, member, connected, now = Date.now()) {
  member.connected = connected;
  member.lastSeenMs = now;
  state.touchedAtMs = now;
  const hasConnectedMember = state.members.some((candidate) => candidate.connected);
  state.emptySinceMs = hasConnectedMember ? null : (state.emptySinceMs ?? now);
}

export function removeMember(state, memberId, now = Date.now()) {
  const index = state.members.findIndex((member) => member.memberId === memberId);
  if (index < 0) return null;
  const [removed] = state.members.splice(index, 1);
  if (removed.isHost && state.members.length) state.members[0].isHost = true;
  state.touchedAtMs = now;
  state.emptySinceMs = state.members.some((member) => member.connected) ? null : (state.emptySinceMs ?? now);
  return removed;
}

export function expireMembers(state, now = Date.now()) {
  const expired = state.members.filter((member) => !member.connected && now - member.lastSeenMs > LIMITS.disconnectGraceMs);
  for (const member of expired) removeMember(state, member.memberId, now);
  return expired;
}

export function isExpired(state, now = Date.now()) {
  return now - state.createdAtMs > LIMITS.partyMaxAgeMs || (state.emptySinceMs !== null && state.emptySinceMs !== undefined && now - state.emptySinceMs > LIMITS.emptyPartyTtlMs);
}

export function membershipResponse(state, member, status = 200, now = Date.now()) {
  return jsonResponse({ code: state.code, token: member.token, you: memberView(member), party: snapshot(state, now), serverMs: now }, status);
}
