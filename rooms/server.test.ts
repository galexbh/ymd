import { createHash, timingSafeEqual } from "node:crypto";
import { beforeEach, describe, expect, it, vi } from "vitest";
import en from "../src/i18n/en.json";
import es from "../src/i18n/es.json";
import server, { Room } from "./server.js";

const KEY = "k".repeat(43);
const ROOM = "r".repeat(22);
const DOOR = "d".repeat(22);
const SECOND = 1000;
const MINUTE = 60 * SECOND;

// ───────────── The runtime of Cloudflare, as small as it can be ─────────────

type Message = { t: string; [field: string]: unknown };

/** The end of a connection that the server holds. */
class FakeSocket {
  binaryType = "blob";
  bufferedAmount = 0;
  /** Everything the person was sent: control as objects, and sealed messages as bytes. */
  sent: (Message | number[])[] = [];
  closed = false;
  /** Whether the person takes what arrives. */
  reads = true;
  #accepted = false;
  #listeners: [string, (event: object) => void][] = [];

  accept(): void {
    this.#accepted = true;
  }
  addEventListener(type: string, listener: (event: object) => void): void {
    this.#listeners.push([type, listener]);
  }
  send(data: string | Uint8Array): void {
    if (!this.#accepted || this.closed) throw new TypeError("Can't call WebSocket send()");
    this.sent.push(typeof data === "string" ? JSON.parse(data) : [...data]);
    if (!this.reads) this.bufferedAmount += data.length;
  }
  close(): void {
    this.closed = true;
  }
  #emit(type: string, event: object): void {
    for (const [name, listener] of this.#listeners) if (name === type) listener(event);
  }

  // What the person does.
  says(message: unknown): void {
    this.saysText(JSON.stringify(message));
  }
  saysText(data: string): void {
    this.#emit("message", { data });
  }
  seals(...bytes: number[]): void {
    expect(this.binaryType).toBe("arraybuffer");
    this.#emit("message", { data: new Uint8Array(bytes).buffer });
  }
  losesConnection(event: "close" | "error" = "close"): void {
    this.closed = true;
    this.#emit(event, {});
  }

  // What the person was told.
  told(t: string): Message[] {
    return this.sent.filter((one): one is Message => !Array.isArray(one) && one.t === t);
  }
  get heard(): number[][] {
    return this.sent.filter((one) => Array.isArray(one));
  }
  get out(): unknown {
    return this.told("out").at(-1)?.why;
  }
}

/** The objects that are in memory, by the name of their room. */
let rooms: Map<string, Room>;
let env: { HOST_KEY?: string; ROOMS: unknown };

beforeEach(() => {
  vi.useFakeTimers();
  rooms = new Map();
  env = {
    HOST_KEY: KEY,
    ROOMS: {
      idFromName: (name: string) => name,
      get: (name: string) => ({
        fetch(request: Request) {
          const room = rooms.get(name) ?? new Room({ abort: () => rooms.delete(name) });
          rooms.set(name, room);
          return room.fetch(request);
        },
      }),
    },
  };
  vi.stubGlobal(
    "WebSocketPair",
    class {
      0 = null;
      1 = new FakeSocket();
      constructor() {
        Object.assign(this, { 0: this[1] });
      }
    },
  );
  // The one of Node does not know 101, nor what goes with it.
  vi.stubGlobal(
    "Response",
    class extends Response {
      webSocket = null;
      constructor(body: BodyInit | null, init: ResponseInit = {}) {
        const upgrade = init.status === 101;
        super(body, upgrade ? {} : init);
        if (upgrade) Object.defineProperty(this, "status", { value: 101 });
        Object.assign(this, { webSocket: init.webSocket });
      }
    },
  );
  Object.assign(crypto.subtle, { timingSafeEqual });
  return () => vi.unstubAllGlobals();
});

// ───────────── People ─────────────

const ask = (path: string, headers: Record<string, string> = {}, method = "GET") =>
  server.fetch(new Request(`https://ymd-rooms.ana.workers.dev${path}`, { method, headers }), env);

const call = (Authorization: string, room = ROOM) =>
  ask(`/v1/rooms/${room}`, { Upgrade: "websocket", Authorization });

async function connect(authorization: string): Promise<FakeSocket> {
  const response = await call(authorization);
  expect(response.status).toBe(101);
  return (response as unknown as { webSocket: FakeSocket }).webSocket;
}

async function openRoom(): Promise<FakeSocket> {
  const host = await connect(`Host ${KEY}`);
  host.says({ t: "open", door: DOOR });
  return host;
}

async function knock(door = DOOR, card = "Y2FyZA"): Promise<FakeSocket> {
  const caller = await connect(`Door ${door}`);
  caller.says({ t: "knock", card });
  return caller;
}

const lastCall = (host: FakeSocket) => host.told("knock").at(-1)?.call;

/** Somebody calls and the host lets them in. */
async function comesIn(host: FakeSocket, door = DOOR) {
  const socket = await knock(door);
  host.says({ t: "admit", call: lastCall(host) });
  const { you, seat } = socket.told("in")[0];
  await vi.advanceTimersByTimeAsync(SECOND); // Nobody else can call at the same moment for ever.
  return { socket, id: you as number, seat: seat as string };
}

/** Time goes by while these people are there. */
async function pass(time: number, ...present: FakeSocket[]): Promise<void> {
  for (let left = time; left > 0; left -= 15 * SECOND) {
    for (const socket of present) socket.says({ t: "here" });
    await vi.advanceTimersByTimeAsync(Math.min(left, 15 * SECOND));
  }
}

// ───────────── Tests ─────────────

describe("the page of an invitation", () => {
  it("says in Spanish and English where it is pasted, and runs nothing", async () => {
    const response = await ask("/");
    const page = await response.text();
    // With the names that things have in ymd.
    for (const { nav, karaoke } of [es, en]) {
      const { menu, enter } = karaoke.online;
      expect(page).toContain(`<b>${nav.karaoke} → ${menu} → ${enter}</b>`);
    }
    expect(page).not.toMatch(/<script|<a |https?:|\son\w+=/);
    expect(response.headers.get("Content-Type")).toBe("text/html; charset=utf-8");
    expect(response.headers.get("Referrer-Policy")).toBe("no-referrer");

    const style = /<style>(.*)<\/style>/s.exec(page)?.[1] ?? "";
    const hash = createHash("sha256").update(style).digest("base64");
    expect(response.headers.get("Content-Security-Policy")).toBe(
      `default-src 'none'; style-src 'sha256-${hash}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
    );
  });
});

describe("the entrance", () => {
  it("says what it is", async () => {
    expect(await (await ask("/v1")).json()).toEqual({ ymd: "rooms", version: 1 });
  });

  it("does not answer to pages, nor to what it does not know", async () => {
    const enter = { Upgrade: "websocket", Authorization: `Host ${KEY}` };
    expect((await ask("/v1", { Origin: "https://example.com" })).status).toBe(403);
    expect((await ask(`/v1/rooms/${ROOM}`, { ...enter, Origin: "null" })).status).toBe(403);
    expect((await ask("/v1", {}, "POST")).status).toBe(405);
    expect((await ask("/v2")).status).toBe(404);
    expect((await ask(`/v1/rooms/${ROOM}x`, enter)).status).toBe(404);
    expect((await ask(`/v1/rooms/${ROOM}`, { Authorization: `Host ${KEY}` })).status).toBe(426);
    for (const other of ["", DOOR, `Bearer ${DOOR}`, `Door ${DOOR.slice(1)}`, `Door ${DOOR}!`]) {
      expect((await call(other)).status).toBe(404);
    }
    expect(rooms.size).toBe(0);
  });

  it("a stranger opens no room", async () => {
    for (const key of ["x".repeat(43), `${"k".repeat(42)}x`, "k".repeat(42), "k".repeat(22)]) {
      expect((await call(`Host ${key}`)).status).toBe(403);
    }
    for (const missing of [undefined, ""]) {
      env.HOST_KEY = missing;
      expect((await call(`Host ${KEY}`)).status).toBe(403);
    }
    expect(rooms.size).toBe(0);
  });

  it("does not tell a wrong door from a room that is not there, and keeps nothing of it", async () => {
    const answers = [await call(`Door ${DOOR}`), await call(`Seat ${DOOR}`)];
    expect(vi.getTimerCount()).toBe(0);
    // With the host in, and still without a door.
    const host = await connect(`Host ${KEY}`);
    answers.push(await call(`Door ${DOOR}`));
    host.says({ t: "open", door: DOOR });
    answers.push(await call(`Door ${"x".repeat(22)}`), await call(`Seat ${"x".repeat(22)}`));
    answers.push(await call(""));
    for (const answer of answers) {
      expect(answer.status).toBe(404);
      expect([...answer.headers]).toEqual([]);
      expect(await answer.text()).toBe("");
    }
  });

  it("tells when the free use of the day is over", async () => {
    const fail = (message: string) => () => ({ fetch: () => Promise.reject(new Error(message)) });
    env.ROOMS = {
      idFromName: String,
      get: fail("Exceeded allowed duration in Durable Objects free tier."),
    };
    expect((await call(`Door ${DOOR}`)).status).toBe(429);
    env.ROOMS = { idFromName: String, get: fail("Network connection lost.") };
    expect((await call(`Door ${DOOR}`)).status).toBe(503);
  });
});

describe("the door", () => {
  it("whoever calls hears nothing until the host lets them in", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    const caller = await knock();
    host.seals(1, 255, 9);
    host.says({ t: "singer", id: ana.id });
    ana.socket.seals(3, 255, 9);
    expect(caller.sent).toEqual([{ t: "wait" }]);

    host.says({ t: "admit", call: lastCall(host) });
    expect(caller.sent.slice(1)).toEqual([
      {
        t: "in",
        you: 2,
        seat: expect.stringMatching(/^[\w-]{22}$/),
        left: 4 * 60 * 60 - 1,
        people: [0, 1, 2],
        away: [],
      },
    ]);
    const joined = { t: "joined", id: 2, call: 2 };
    expect(host.sent.at(-1)).toEqual(joined);
    expect(ana.socket.sent.at(-1)).toEqual(joined);
  });

  it("the host is told of a call that ends without coming in", async () => {
    const host = await openRoom();
    const refused = await knock();
    host.says({ t: "refuse", call: 1 });
    expect(refused.out).toBe("refused");
    expect(refused.closed).toBe(true);
    const gone = await knock();
    gone.losesConnection("error");
    const tired = await knock();
    tired.says({ t: "leave" });
    expect(tired.closed).toBe(true);
    expect(host.told("unknock").map(({ call }) => call)).toEqual([1, 2, 3]);
    // Too late to let them in, and nobody gets in for them.
    host.says({ t: "admit", call: 2 });
    expect(host.told("joined")).toEqual([]);
    expect(host.closed).toBe(false);
  });

  it.each([
    ["no card", { t: "knock" }],
    ["a card that is not text", { t: "knock", card: ["abc"] }],
    ["an empty card", { t: "knock", card: "" }],
    ["a card with other letters", { t: "knock", card: "<b>" }],
    ["a card that is too big", { t: "knock", card: "x".repeat(1025) }],
    ["something else before knocking", { t: "here" }],
    ["an order", { t: "admit", call: 1 }],
  ])("whoever comes with %s is put out", async (_, message) => {
    const host = await openRoom();
    const caller = await connect(`Door ${DOOR}`);
    caller.says(message);
    expect(caller.out).toBe("rude");
    expect(host.told("knock")).toEqual([]);
  });

  it("takes the biggest card, and only one", async () => {
    const host = await openRoom();
    const card = "x".repeat(1024);
    const caller = await knock(DOOR, card);
    expect(host.told("knock")).toEqual([{ t: "knock", call: 1, card }]);
    caller.says({ t: "knock", card });
    expect(caller.out).toBe("rude");
  });

  it("whoever is waiting can speak to nobody", async () => {
    const host = await openRoom();
    const caller = await knock();
    caller.seals(1, 255, 9);
    expect(caller.out).toBe("rude");
    expect(host.heard).toEqual([]);
  });

  it("4 can be calling at the same time", async () => {
    await openRoom();
    const callers = [await knock(), await knock(), await knock(), await knock()];
    await vi.advanceTimersByTimeAsync(5 * SECOND);
    expect((await call(`Door ${DOOR}`)).status).toBe(409);
    callers[0].says({ t: "leave" });
    expect((await knock()).sent).toEqual([{ t: "wait" }]);
  });

  it("calling again and again does not flood the host", async () => {
    const host = await openRoom();
    for (let i = 0; i < 4; i++) (await knock()).says({ t: "leave" });
    for (let i = 0; i < 50; i++) expect((await call(`Door ${DOOR}`)).status).toBe(409);
    expect(host.told("knock")).toHaveLength(4);
  });

  it("whoever does not say who they are has 30 seconds", async () => {
    const host = await openRoom();
    const caller = await connect(`Door ${DOOR}`);
    await pass(29 * SECOND, host);
    expect(caller.closed).toBe(false);
    await pass(6 * SECOND, host);
    expect(caller.out).toBe("rude");
  });

  it("a new door leaves out whoever was calling at the old one", async () => {
    const host = await openRoom();
    const caller = await knock();
    host.says({ t: "open", door: DOOR });
    expect(caller.closed).toBe(false);
    host.says({ t: "open", door: "e".repeat(22) });
    expect(caller.out).toBe("refused");
    expect((await call(`Door ${DOOR}`)).status).toBe(404);
    expect((await call(`Door ${"e".repeat(22)}`)).status).toBe(101);
  });

  it("8 fit in the room, counting whoever is away", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    for (let i = 0; i < 4; i++) await comesIn(host);
    ana.socket.losesConnection();
    const waiting = [await knock(), await knock(), await knock()];
    for (const call of [6, 7, 8]) host.says({ t: "admit", call });
    expect(waiting.map((one) => one.told("in").length)).toEqual([1, 1, 0]);
    expect(waiting[2].out).toBe("full");
    expect(host.told("unknock")).toEqual([{ t: "unknock", call: 8 }]);
    await vi.advanceTimersByTimeAsync(SECOND);
    expect((await call(`Door ${DOOR}`)).status).toBe(409);
  });

  it("whoever does not fit gets no connection to keep", async () => {
    await openRoom();
    for (let i = 0; i < 4; i++) await knock();
    await vi.advanceTimersByTimeAsync(5 * SECOND);
    const made = vi.fn();
    vi.stubGlobal("WebSocketPair", made);
    for (let i = 0; i < 10; i++) expect((await call(`Door ${DOOR}`)).status).toBe(409);
    expect(made).not.toHaveBeenCalled();
  });

  it("gives each number once, and never the ones that are not for people", async () => {
    const host = await openRoom();
    for (let id = 1; id <= 250; id++) {
      const guest = await comesIn(host);
      expect(guest.id).toBe(id);
      guest.socket.says({ t: "leave" });
      host.says({ t: "here" });
    }
    const late = await knock();
    host.says({ t: "admit", call: lastCall(host) });
    expect(late.out).toBe("full");
  });
});

describe("what goes through the room", () => {
  it("nobody speaks for another", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    ana.socket.seals(1, 255, 0, 2, 7);
    expect(host.heard).toEqual([[1, 1, 0, 2, 7]]);
    expect(beto.socket.heard).toEqual([[1, 1, 0, 2, 7]]);
    expect(ana.socket.heard).toEqual([]);

    // Nor comes back in the place of the host with something that is not the key.
    const [{ seat }] = host.told("in");
    expect((await call(`Seat ${seat}`)).status).toBe(404);
  });

  it("goes only to whom it is for", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    host.seals(2, beto.id, 7);
    ana.socket.seals(1, 0, 8);
    ana.socket.seals(1, 99, 9); // Nobody has that number.
    ana.socket.seals(1, ana.id, 9);
    expect(ana.socket.heard).toEqual([]);
    expect(beto.socket.heard).toEqual([[2, 0, 7]]);
    expect(host.heard).toEqual([[1, 1, 8]]);
    expect(ana.socket.closed).toBe(false);
  });

  it("only who sings is heard singing", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    ana.socket.seals(3, 255, 1);
    host.says({ t: "singer", id: ana.id });
    ana.socket.seals(3, 255, 2);
    host.says({ t: "singer", id: beto.id });
    ana.socket.seals(3, 255, 3);
    host.says({ t: "singer", id: null });
    beto.socket.seals(3, 255, 4);
    host.says({ t: "singer", id: 0 });
    host.seals(3, 255, 5);
    expect(beto.socket.heard).toEqual([
      [3, 1, 2],
      [3, 0, 5],
    ]);
    expect(ana.socket.heard).toEqual([[3, 0, 5]]);
    expect(ana.socket.closed || beto.socket.closed).toBe(false);
  });

  it.each([
    ["admit", { t: "admit", call: 3 }],
    ["refuse", { t: "refuse", call: 3 }],
    ["put_out", { t: "put_out", id: 2, door: "e".repeat(22) }],
    ["singer", { t: "singer", id: 1 }],
    ["open", { t: "open", door: "e".repeat(22) }],
  ])("only the host gives orders: %s", async (_, order) => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    const caller = await knock();
    ana.socket.says(order);
    expect(ana.socket.out).toBe("rude");
    expect(beto.socket.closed).toBe(false);
    expect(caller.sent).toEqual([{ t: "wait" }]);
    expect((await call(`Door ${DOOR}`)).status).toBe(101);
  });

  it("only the host gives orders: sealed ones", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    host.seals(2, 255, 1);
    ana.socket.seals(2, 255, 2);
    expect(ana.socket.out).toBe("rude");
    expect(beto.socket.heard).toEqual([[2, 0, 1]]);
  });

  it("who is put out hears nothing more", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    host.says({ t: "singer", id: ana.id });
    // Ana also calls from another place, with the invitation she has.
    const again = await knock();
    host.says({ t: "put_out", id: ana.id, door: "e".repeat(22) });
    const told = ana.socket.sent.length;
    expect(ana.socket.sent.at(-1)).toEqual({ t: "out", why: "put_out" });
    expect(ana.socket.closed).toBe(true);
    expect(again.out).toBe("refused");

    // Even if her side does not close the connection, she is not heard either.
    ana.socket.seals(1, 255, 6);
    ana.socket.seals(3, 255, 6);
    ana.socket.says({ t: "leave" });
    host.seals(1, 255, 7);
    host.seals(1, ana.id, 7);
    beto.socket.seals(1, 255, 8);
    expect(ana.socket.sent).toHaveLength(told);
    expect(beto.socket.heard).toEqual([[1, 0, 7]]);
    expect(beto.socket.told("left")).toEqual([{ t: "left", id: ana.id }]);
    expect((await call(`Seat ${ana.seat}`)).status).toBe(404);
    expect((await call(`Door ${DOOR}`)).status).toBe(404);
  });

  it.each([undefined, null, "", "corta", `${DOOR}!`, [DOOR]])(
    "a door that is not one opens nothing: %j",
    async (door) => {
      for (const order of [
        { t: "open", door },
        { t: "put_out", id: 1, door },
      ]) {
        const host = await openRoom();
        host.says(order);
        expect(host.out).toBe("rude");
        expect((await call(`Door ${DOOR}`)).status).toBe(101);
      }
    },
  );

  it("changes the door even if who is put out has just left", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    ana.socket.says({ t: "leave" });
    host.says({ t: "put_out", id: ana.id, door: "e".repeat(22) });
    expect((await call(`Door ${DOOR}`)).status).toBe(404);
    host.says({ t: "put_out", id: 0, door: DOOR });
    expect(host.closed).toBe(false);
  });
});

describe("who does not behave", () => {
  const junk = ["", "{", "null", "1", "[]", '"leave"', "{}", '{"t":null}', '{"t":["leave"]}'];

  it.each([
    ...junk.map((text) => [`says ${text || "nothing"}`, (one: FakeSocket) => one.saysText(text)]),
    ["knocks from inside", (one: FakeSocket) => one.says({ t: "knock", card: "abc" })],
    ["sends an empty message", (one: FakeSocket) => one.seals()],
    ["sends one without destination", (one: FakeSocket) => one.seals(1)],
    ["uses a channel that does not exist", (one: FakeSocket) => one.seals(4, 255, 1)],
    ["sings to one person", (one: FakeSocket) => one.seals(3, 0, 1)],
    ["sends too much", (one: FakeSocket) => one.seals(1, 255, ...Array<number>(4095).fill(0))],
    ["writes too much", (one: FakeSocket) => one.says({ t: "here", x: "x".repeat(4096) })],
  ] as [string, (one: FakeSocket) => void][])(
    "a rude guest is put out: %s",
    async (_, misbehave) => {
      const host = await openRoom();
      const [ana, beto] = [await comesIn(host), await comesIn(host)];
      misbehave(ana.socket);
      expect(ana.socket.out).toBe("rude");
      expect(ana.socket.closed).toBe(true);
      expect(beto.socket.heard).toEqual([]);
      expect(host.told("left")).toEqual([{ t: "left", id: ana.id }]);
      expect((await call(`Seat ${ana.seat}`)).status).toBe(404);

      // From the host it is a failure: the connection ends, and the room waits for them.
      misbehave(host);
      expect(host.out).toBe("rude");
      expect(beto.socket.closed).toBe(false);
      expect((await connect(`Host ${KEY}`)).told("in")[0].people).toEqual([0, beto.id]);
    },
  );

  it("passes the biggest message whole", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    ana.socket.seals(1, 255, ...Array<number>(4094).fill(3));
    expect(host.heard[0]).toHaveLength(4096);
  });

  it("allows 20 messages a second, with a margin of 60", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    await vi.advanceTimersByTimeAsync(5 * SECOND);
    for (let i = 0; i < 60; i++) ana.socket.seals(1, 255, 1);
    for (let second = 0; second < 10; second++) {
      await vi.advanceTimersByTimeAsync(SECOND);
      for (let i = 0; i < 20; i++) ana.socket.seals(1, 255, 1);
    }
    expect(ana.socket.closed).toBe(false);
    ana.socket.seals(1, 255, 1);
    expect(ana.socket.out).toBe("rude");
    expect(beto.socket.heard).toHaveLength(260);
  });

  it("coming back again and again is rude too", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    const last: FakeSocket[] = [ana.socket];
    for (let i = 0; i < 5; i++) last.push(await connect(`Seat ${ana.seat}`));
    expect(last.map(({ out }) => out)).toEqual([...Array(5).fill("replaced"), "rude"]);
    expect(host.told("back")).toHaveLength(4);
    expect((await call(`Seat ${ana.seat}`)).status).toBe(404);
  });

  it("a slow guest delays nobody", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    ana.socket.reads = false;
    const voice = Array<number>(4094).fill(1);
    for (let i = 0; i < 65; i++) {
      host.seals(1, 255, ...voice);
      await vi.advanceTimersByTimeAsync(100);
    }
    // 64 messages of 4096 bytes are the 256 KB that can wait.
    expect(ana.socket.heard).toHaveLength(65);
    expect(ana.socket.out).toBe("slow");
    expect(beto.socket.heard).toHaveLength(65);
    // They were not rude, so they can come back.
    expect(host.told("away")).toEqual([{ t: "away", id: ana.id }]);
    expect((await connect(`Seat ${ana.seat}`)).told("in")).toHaveLength(1);
  });

  it("whoever has just closed does not stop what goes to the others", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    ana.socket.closed = true; // And the "close" event has not arrived yet.
    host.seals(1, 255, 7);
    expect(beto.socket.heard).toEqual([[1, 0, 7]]);
  });

  it("whoever says nothing for 45 seconds is taken for lost", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    const caller = await knock();
    ana.socket.says({ t: "here" });
    expect(ana.socket.sent.at(-1)).toEqual({ t: "here" });
    await pass(44 * SECOND, host);
    expect(ana.socket.closed || caller.closed).toBe(false);
    await pass(6 * SECOND, host);
    expect(ana.socket.out).toBe("slow");
    expect(caller.out).toBe("slow");
    expect(host.told("away")).toEqual([{ t: "away", id: ana.id }]);
    expect(host.told("unknock")).toHaveLength(1);
    expect(host.closed).toBe(false);
  });
});

describe("coming and going", () => {
  it("a cut does not end the room", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    host.says({ t: "singer", id: ana.id });
    ana.socket.losesConnection();
    expect(beto.socket.told("away")).toEqual([{ t: "away", id: ana.id }]);
    host.seals(1, 255, 7);
    expect(beto.socket.heard).toEqual([[1, 0, 7]]);
    await pass(119 * SECOND, host, beto.socket);

    const back = await connect(`Seat ${ana.seat}`);
    const [state] = back.told("in");
    expect(state).toMatchObject({ you: ana.id, seat: ana.seat, people: [0, 1, 2], away: [] });
    expect(host.told("back")).toEqual([{ t: "back", id: ana.id }]);
    back.seals(3, 255, 8);
    expect(beto.socket.heard.at(-1)).toEqual([3, ana.id, 8]);
  });

  it("the seat of who is away is kept 2 minutes", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    host.says({ t: "singer", id: ana.id });
    ana.socket.losesConnection();
    await comesIn(host).then(({ socket }) => {
      expect(socket.told("in")[0].away).toEqual([{ id: ana.id, left: 120 }]);
      socket.says({ t: "leave" });
    });
    await pass(125 * SECOND, host, beto.socket);
    expect(host.told("left").at(-1)).toEqual({ t: "left", id: ana.id });
    expect((await call(`Seat ${ana.seat}`)).status).toBe(404);
  });

  it("whoever comes in late is told how long the seat of who is away still waits", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    ana.socket.losesConnection();
    await pass(28_500, host, beto.socket);
    const awayFor = (socket: FakeSocket) => socket.told("in")[0].away;
    // Whole seconds, as those of the room.
    const { socket } = await comesIn(host);
    expect(awayFor(socket)).toEqual([{ id: ana.id, left: 92 }]);
    // Also whoever comes back, and of each one their own.
    beto.socket.losesConnection();
    await pass(10 * SECOND, host, socket);
    const back = await connect(`Seat ${beto.seat}`);
    expect(awayFor(back)).toEqual([{ id: ana.id, left: 81 }]);
    // The room looks every 5 seconds, so a seat can be there for a while without any time.
    await pass(83 * SECOND, host, socket, back);
    expect(awayFor((await comesIn(host)).socket)).toEqual([{ id: ana.id, left: 0 }]);
  });

  it("a second connection with the same seat replaces the first", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    const second = await connect(`Seat ${ana.seat}`);
    expect(ana.socket.out).toBe("replaced");
    // The end of the first arrives later, and it is not hers any more.
    ana.socket.losesConnection();
    ana.socket.seals(1, 255, 6);
    second.seals(1, 255, 7);
    expect(host.told("away")).toEqual([]);
    expect(host.told("back")).toEqual([{ t: "back", id: ana.id }]);
    expect(host.heard).toEqual([[1, 1, 7]]);
  });

  it("the host comes back to the same room, and hears who is still calling", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    host.losesConnection();
    expect(ana.socket.told("away")).toEqual([{ t: "away", id: 0 }]);
    const caller = await knock();
    expect(caller.sent).toEqual([{ t: "wait" }]);
    await pass(100 * SECOND, ana.socket, caller);
    await connect(`Door ${DOOR}`); // Who has not said who they are is not announced.

    const back = await connect(`Host ${KEY}`);
    expect(back.told("in")[0]).toMatchObject({ you: 0, seat: host.told("in")[0].seat });
    expect(back.told("in")[0].left).toBeLessThan(4 * 60 * 60 - 99);
    expect(back.told("knock")).toEqual([{ t: "knock", call: 2, card: "Y2FyZA" }]);
    expect(ana.socket.told("back")).toEqual([{ t: "back", id: 0 }]);
    back.says({ t: "admit", call: 2 });
    expect(caller.told("in")).toHaveLength(1);
  });

  it("the room waits 2 minutes for the host", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    host.losesConnection();
    await pass(119 * SECOND, ana.socket);
    expect(ana.socket.closed).toBe(false);
    await pass(6 * SECOND, ana.socket);
    expect(ana.socket.out).toBe("over");
    expect((await call(`Seat ${ana.seat}`)).status).toBe(404);
    expect((await call(`Door ${DOOR}`)).status).toBe(404);
  });

  it("a guest leaves for good, and the room ends when the host leaves", async () => {
    const host = await openRoom();
    const [ana, beto] = [await comesIn(host), await comesIn(host)];
    const caller = await knock();
    ana.socket.says({ t: "leave" });
    expect(ana.socket.closed).toBe(true);
    expect(beto.socket.told("left")).toEqual([{ t: "left", id: ana.id }]);
    expect((await call(`Seat ${ana.seat}`)).status).toBe(404);
    host.says({ t: "leave" });
    expect(beto.socket.out).toBe("over");
    expect(caller.out).toBe("over");
  });

  it("the room ends after 4 hours, and nothing of it stays in memory", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    await pass(4 * 60 * MINUTE - 2 * SECOND, host, ana.socket);
    expect(ana.socket.closed).toBe(false);
    await pass(6 * SECOND, host, ana.socket);
    expect(ana.socket.out).toBe("over");
    expect(host.out).toBe("over");
    // Even if somebody does not close their side.
    await vi.advanceTimersByTimeAsync(10 * SECOND);
    expect(rooms.size).toBe(0);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("a room that opens again does not end with the one before", async () => {
    const host = await openRoom();
    const ana = await comesIn(host);
    host.says({ t: "singer", id: 0 });
    await knock();
    host.says({ t: "leave" });
    const again = await connect(`Host ${KEY}`);
    expect(again.told("in")[0]).toMatchObject({ people: [0] });
    expect(again.told("in")[0].seat).not.toBe(host.told("in")[0].seat);
    again.says({ t: "admit", call: 2 }); // Who was calling is not there any more.
    expect(again.told("joined")).toEqual([]);
    again.says({ t: "open", door: DOOR });
    await pass(MINUTE, again);
    expect(rooms.size).toBe(1);
    const beto = await comesIn(again);
    expect(beto.id).toBeGreaterThan(ana.id);
    again.seals(3, 255, 1); // Nobody has been named to sing yet.
    expect(beto.socket.heard).toEqual([]);
  });

  it("a room where the host never says the door ends in 30 seconds", async () => {
    const host = await connect(`Host ${KEY}`);
    await pass(35 * SECOND, host);
    expect(host.out).toBe("over");
  });
});
