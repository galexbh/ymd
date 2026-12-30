// The server of ymd's online rooms: a Cloudflare Worker with one Durable Object for each room.
//
// ymd uploads this file, as it is, to the account of whoever creates the room, so it is written to
// be read before that. All it does is pass messages between the people of a room. It cannot read
// them, because they come encrypted from one ymd to another. It stores nothing and logs nothing.
//
//   GET /                  a page for whoever opens an invitation in a browser
//   GET /v1                {"ymd":"rooms","version":1}
//   GET /v1/rooms/<room>   a WebSocket, with one of these in the Authorization header:
//     Host <key>           the owner of this server: opens the room, or comes back to it
//     Door <door>          somebody with the invitation, who waits until the host lets them in
//     Seat <seat>          somebody who was inside and lost the connection
//                        Without a WebSocket: 403 for another key, 404 for a room that is not there
//                        or another door, 409 when nobody else fits, 429 when the day is used up
//
// The protocol is in docs/specs/salas.md of https://github.com/Sakuori/ymd

// Numbers of people. The host is always 0, and the others count from 1 without repeating any.
const HOST = 0;
const LAST_NUMBER = 250;
const EVERYBODY = 255; // Only as a destination: everybody else.

// The first byte of a sealed message: what anybody says, what the host orders, and who sings.
const TALK = 1;
const ORDERS = 2;
const VOICE = 3;

const PEOPLE = 8;
const CALLERS = 4;
const MESSAGE_BYTES = 4096;
const WAITING_BYTES = 256 * 1024; // What can be waiting for somebody who reads slowly.

// Messages of each person. Coming in costs more, because it gives work to the host.
const PER_SECOND = 20;
const MARGIN = 60;
const COMING_IN = 15;

const SECOND = 1000;
const ROOM_TIME = 4 * 60 * 60 * SECOND;
const AWAY_TIME = 2 * 60 * SECOND;
const FIRST_WORD_TIME = 30 * SECOND;
const SILENCE_TIME = 45 * SECOND;
const CLOSING_TIME = 10 * SECOND;
const TICK = 5 * SECOND;

const PAGE = `<!doctype html>
<html lang="es">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<meta name="color-scheme" content="light dark">
<title>ymd</title>
<style>body{max-width:34rem;margin:15vh auto;padding:0 1.5rem;font:1.125rem/1.6 system-ui}</style>
<p>Esto es una invitación para cantar con ymd. Copia la dirección de esta página y pégala en ymd: <b>Karaoke → Cantar en línea → Entrar a una sala</b>.</p>
<p lang="en">This is an invitation to sing with ymd. Copy the address of this page and paste it in ymd: <b>Karaoke → Sing online → Join a room</b>.</p>
</html>
`;
const PAGE_HEADERS = {
  "Content-Type": "text/html; charset=utf-8",
  // No scripts and nothing from outside. The hash is the one of the style above.
  "Content-Security-Policy":
    "default-src 'none'; style-src 'sha256-RnhX30wkbo88eQPvDXOTwlZ9b7XLL/NHkL2Hofo5l3E='; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
  "Referrer-Policy": "no-referrer",
  "X-Content-Type-Options": "nosniff",
};

export default {
  async fetch(request, env) {
    // A browser says from which page it calls. ymd is not a page, and no page has business here.
    if (request.headers.has("Origin")) return answer(403);
    if (request.method !== "GET") return answer(405);
    const { pathname } = new URL(request.url);
    if (pathname === "/") return new Response(PAGE, { headers: PAGE_HEADERS });
    if (pathname === "/v1") return Response.json({ ymd: "rooms", version: 1 });

    const room = /^\/v1\/rooms\/([\w-]{22})$/.exec(pathname)?.[1];
    if (!room) return answer(404);
    if (request.headers.get("Upgrade")?.toLowerCase() !== "websocket") return answer(426);
    const { kind, secret } = credential(request);
    if (!kind) return answer(404);
    // The key is checked here and only here: nothing but this Worker can reach a room.
    if (kind === "Host" && !same(secret, env.HOST_KEY)) return answer(403);
    try {
      return await env.ROOMS.get(env.ROOMS.idFromName(room)).fetch(request);
    } catch (error) {
      // Cloudflare says it in words when the account has used up what is free in a day.
      return answer(/free tier/i.test(String(error)) ? 429 : 503);
    }
  },
};

// One room. It lives in the memory of this object while somebody is connected, and nowhere else.
export class Room {
  #people = new Map(); // By number: who is inside, and who is away with their seat kept.
  #callers = new Map(); // By call: who is at the door.
  #door = "";
  #singer = null;
  #lastNumber = HOST;
  #lastCall = 0;
  #arrivals = newBudget();
  #ends = 0;
  #timer;
  #state;

  constructor(state) {
    this.#state = state;
  }

  async fetch(request) {
    const { kind, secret } = credential(request);
    if (kind === "Host") return this.#sit(this.#people.get(HOST) ?? this.#open());
    if (kind === "Door" && same(secret, this.#door)) return this.#call();
    if (kind === "Seat") {
      for (const person of this.#people.values()) {
        if (person.id !== HOST && same(secret, person.seat)) return this.#sit(person);
      }
    }
    // A room that is not there answers the same as a wrong door, and leaves no timer behind.
    return answer(404);
  }

  // ───────────── Coming in ─────────────

  // Opens the room with the host in it. It has no door until the host says which one.
  #open() {
    const host = newMember(HOST);
    this.#people.set(HOST, host);
    this.#ends = Date.now() + ROOM_TIME;
    this.#wait();
    return host;
  }

  // Connects somebody who has a seat, in place of the connection they had.
  #sit(person) {
    this.#cut(person, "replaced");
    const response = this.#connect(person);
    if (!spend(person.budget, COMING_IN)) {
      this.#drop(person, "rude");
      return response;
    }
    this.#welcome(person);
    // Told even if nobody had noticed the cut: the host has to tell them again how things are.
    this.#tell({ t: "back", id: person.id }, person);
    if (person.id === HOST) for (const caller of this.#callers.values()) this.#announce(caller);
    return response;
  }

  // Connects somebody who calls at the door. Whoever does not fit gets no connection at all: one
  // that is only asked to close stays for as long as they want.
  #call() {
    const fits = this.#people.size < PEOPLE && this.#callers.size < CALLERS;
    if (!fits || !spend(this.#arrivals, COMING_IN)) return answer(409);
    const caller = newMember(null);
    caller.call = ++this.#lastCall;
    this.#callers.set(caller.call, caller);
    return this.#connect(caller);
  }

  #connect(member) {
    const { 0: theirs, 1: socket } = new WebSocketPair();
    socket.binaryType = "arraybuffer";
    socket.accept();
    member.socket = socket;
    member.since = Date.now();
    socket.addEventListener("message", ({ data }) => this.#hear(member, socket, data));
    const lost = () => member.socket === socket && this.#drop(member);
    socket.addEventListener("close", lost);
    socket.addEventListener("error", lost);
    return new Response(null, { status: 101, webSocket: theirs });
  }

  #welcome(person) {
    const now = Date.now();
    const people = [...this.#people.values()];
    const away = people.filter(({ socket }) => !socket);
    this.#send(person, {
      t: "in",
      you: person.id,
      seat: person.seat,
      left: Math.ceil((this.#ends - now) / SECOND),
      people: people.map(({ id }) => id),
      // The clock looks every few seconds, so there can be a seat whose time is already over.
      away: away.map(({ id, since }) => {
        return { id, left: Math.max(0, Math.ceil((since + AWAY_TIME - now) / SECOND)) };
      }),
    });
  }

  #announce({ call, card }) {
    if (card) this.#send(this.#people.get(HOST), { t: "knock", call, card });
  }

  // ───────────── What they say ─────────────

  // Everything that comes in goes through here. What the protocol does not allow is rude.
  #hear(member, socket, data) {
    // From somebody already cut, or from a connection already replaced: it does not count.
    if (member.socket !== socket) return;
    member.since = Date.now();
    const text = typeof data === "string";
    const allowed =
      (text ? data.length : data.byteLength) <= MESSAGE_BYTES &&
      spend(member.budget, 1) &&
      (text ? this.#obey(member, data) : this.#pass(member, new Uint8Array(data)));
    if (!allowed) this.#drop(member, "rude");
  }

  // Passes a sealed message on, and returns whether they can say it.
  #pass(from, message) {
    const [channel, to] = message;
    if (from.id === null || message.length < 2) return false;
    if (channel === VOICE) {
      if (to !== EVERYBODY) return false;
      // Not rude: the host has just named another singer, and this was on its way.
      if (from.id !== this.#singer) return true;
    } else if (channel !== TALK && !(channel === ORDERS && from.id === HOST)) {
      return false;
    }
    // The room says who it is from, so nobody can speak for another.
    message[1] = from.id;
    for (const person of this.#people.values()) {
      if (person !== from && (to === EVERYBODY || to === person.id)) this.#send(person, message);
    }
    return true;
  }

  // Does what a control message asks for, and returns whether they can ask for it.
  #obey(member, text) {
    let message;
    try {
      message = JSON.parse(text) ?? {};
    } catch {
      return false;
    }
    const waiting = member.id === null;
    switch (message.t) {
      case "leave":
        if (member.id === HOST) this.#end("over");
        else if (waiting) this.#drop(member);
        else this.#remove(member);
        return true;
      case "here":
        // Before knocking it would be a way to stay at the door without saying who they are.
        if (waiting && !member.card) return false;
        this.#send(member, { t: "here" });
        return true;
      case "knock":
        if (!waiting || member.card || !isCard(message.card)) return false;
        member.card = message.card;
        this.#send(member, { t: "wait" });
        this.#announce(member);
        return true;
      default:
        return member.id === HOST && this.#order(message);
    }
  }

  // What only the host can ask for. To name somebody who has just left is not a fault.
  #order({ t, id, call, door }) {
    const caller = this.#callers.get(call);
    const person = this.#people.get(id);
    switch (t) {
      case "open":
        if (!isDoor(door)) return false;
        this.#changeDoor(door);
        return true;
      case "admit":
        if (caller?.card) this.#admit(caller);
        return true;
      case "refuse":
        if (caller?.card) this.#drop(caller, "refused");
        return true;
      case "put_out":
        if (!isDoor(door)) return false;
        if (person && id !== HOST) this.#remove(person, "put_out");
        this.#changeDoor(door);
        return true;
      case "singer":
        this.#singer = person ? id : null;
        return true;
      default:
        return false;
    }
  }

  #admit(caller) {
    if (this.#people.size >= PEOPLE || this.#lastNumber >= LAST_NUMBER) {
      this.#drop(caller, "full");
      return;
    }
    this.#callers.delete(caller.call);
    caller.id = ++this.#lastNumber;
    this.#people.set(caller.id, caller);
    this.#welcome(caller);
    this.#tell({ t: "joined", id: caller.id, call: caller.call }, caller);
  }

  // Whoever was calling at the old door has to call at the new one.
  #changeDoor(door) {
    if (door === this.#door) return;
    this.#door = door;
    for (const caller of this.#callers.values()) this.#drop(caller, "refused");
  }

  // ───────────── What they are told ─────────────

  #send(member, message) {
    const { socket } = member;
    if (!socket) return;
    try {
      socket.send(message instanceof Uint8Array ? message : JSON.stringify(message));
    } catch {
      return; // They have just closed: the "close" event is on its way.
    }
    // `send` never waits, so somebody slow only fills their own queue.
    if (socket.bufferedAmount > WAITING_BYTES) this.#drop(member, "slow");
  }

  #tell(message, except) {
    for (const person of this.#people.values()) if (person !== except) this.#send(person, message);
  }

  // ───────────── Going out ─────────────

  // Ends a connection. From here on nothing else is sent to it, nor heard from it.
  #cut(member, why) {
    const { socket } = member;
    if (!socket) return;
    member.socket = null;
    member.since = Date.now();
    try {
      if (why) socket.send(JSON.stringify({ t: "out", why }));
      socket.close(1000);
    } catch {
      // It was already closed, which is what was wanted.
    }
  }

  // For a connection that failed or broke the rules. The seat is kept for a while, except the one
  // of a rude guest. The host keeps it always: with the key they could open another room anyway.
  #drop(member, why) {
    if (member.id === null) {
      this.#cut(member, why);
      this.#callers.delete(member.call);
      if (member.card) this.#send(this.#people.get(HOST), { t: "unknock", call: member.call });
    } else if (why === "rude" && member.id !== HOST) {
      this.#remove(member, why);
    } else {
      this.#cut(member, why);
      this.#tell({ t: "away", id: member.id });
    }
  }

  // Takes a guest out for good, seat and all.
  #remove(person, why) {
    this.#cut(person, why);
    this.#people.delete(person.id);
    this.#tell({ t: "left", id: person.id });
  }

  #end(why) {
    for (const member of [...this.#people.values(), ...this.#callers.values()]) {
      this.#cut(member, why);
    }
    this.#people.clear();
    this.#callers.clear();
    this.#door = "";
    this.#singer = null;
    // `close` only asks. Whoever does not answer would keep the room, and its bill, going.
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#state.abort(), CLOSING_TIME);
  }

  // ───────────── The clock ─────────────

  // A short timer that starts again each time, and not one of 4 hours: because of a timer,
  // Cloudflare keeps an object in memory for 15 minutes at most.
  #wait() {
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#look(), TICK);
  }

  // Looks for whoever has run out of time.
  #look() {
    const now = Date.now();
    const host = this.#people.get(HOST);
    const deserted = !host.socket && now - host.since >= AWAY_TIME;
    const doorless = !this.#door && now >= this.#ends - ROOM_TIME + FIRST_WORD_TIME;
    if (now >= this.#ends || deserted || doorless) {
      this.#end("over");
      return;
    }
    this.#wait();
    for (const member of [...this.#people.values(), ...this.#callers.values()]) {
      const time = now - member.since;
      if (!member.socket) {
        if (time >= AWAY_TIME) this.#remove(member);
      } else if (member.id === null && !member.card) {
        if (time >= FIRST_WORD_TIME) this.#drop(member, "rude");
      } else if (time >= SILENCE_TIME) {
        this.#drop(member, "slow");
      }
    }
  }
}

// ───────────── Small things ─────────────

const answer = (status) => new Response(null, { status });

// `id` is null at the door, and `socket` while they are away. `since` is when they were last heard,
// or when they went away. `card` is what they showed at the door, and `seat` what they return with.
function newMember(id) {
  const random = String.fromCharCode(...crypto.getRandomValues(new Uint8Array(16)));
  const seat = btoa(random).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
  return { id, call: 0, card: "", seat, socket: null, since: 0, budget: newBudget() };
}

// What somebody can still say before they are rude. It fills up again with time.
const newBudget = () => ({ left: MARGIN, at: Date.now() });

function spend(budget, cost) {
  const now = Date.now();
  budget.left = Math.min(MARGIN, budget.left + ((now - budget.at) / SECOND) * PER_SECOND);
  budget.at = now;
  if (budget.left < cost) return false;
  budget.left -= cost;
  return true;
}

const isDoor = (door) => typeof door === "string" && /^[\w-]{22}$/.test(door);
const isCard = (card) => typeof card === "string" && /^[\w-]{1,1024}$/.test(card);

function credential(request) {
  const header = request.headers.get("Authorization") ?? "";
  const [, kind, secret] = /^(Host|Door|Seat) ([\w-]{22,43})$/.exec(header) ?? [];
  return { kind, secret };
}

// Compares two secrets in a time that does not tell how much of them is right.
function same(given, secret) {
  if (!secret || given.length !== secret.length) return false;
  const encoder = new TextEncoder();
  return crypto.subtle.timingSafeEqual(encoder.encode(given), encoder.encode(secret));
}
