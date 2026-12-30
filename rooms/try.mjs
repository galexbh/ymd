// Tries server.js for real: opens a room, lets 7 guests in and has one of them sing for a minute,
// while another is put out, another loses the connection and comes back, and another one floods the
// room. Then somebody stops reading, and the host leaves. It prints what the others noticed.
//
//   node rooms/try.mjs <address> <key>          e.g. http://127.0.0.1:8787 and HOST_KEY
//
// The address is the one of the runtime of Cloudflare on this computer. It is not a dependency of
// ymd: install `workerd` in a folder outside of the repository, put there a copy of server.js and
// this `rooms.capnp`, and run `npx workerd serve rooms.capnp`. It needs no account and no internet.
//
//   using Workerd = import "/workerd/workerd.capnp";
//   const config :Workerd.Config = (
//     services = [(name = "main", worker = .rooms)],
//     sockets = [(name = "http", address = "127.0.0.1:8787", http = (), service = "main")],
//   );
//   const rooms :Workerd.Worker = (
//     modules = [(name = "server.js", esModule = embed "server.js")],
//     compatibilityDate = "2026-12-01",
//     durableObjectNamespaces = [(className = "Room", uniqueKey = "rooms", enableSql = true)],
//     durableObjectStorage = (inMemory = void),
//     bindings = [
//       (name = "ROOMS", durableObjectNamespace = "Room"),
//       (name = "HOST_KEY", text = "<43 letters of base64url>"),
//     ],
//   );

import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import http from "node:http";
import https from "node:https";
import { setTimeout as sleep } from "node:timers/promises";

const [address, key] = process.argv.slice(2);
if (!address || !key) throw new Error("usage: node rooms/try.mjs <address> <key>");

const SECONDS = 60;
const PER_SECOND = 10;
const VOICE_BYTES = 400;

const secret = () => randomBytes(16).toString("base64url");
const url = new URL(`/v1/rooms/${secret()}`, address);
let door = secret();
const delays = [];

/** Somebody connected. Keeps what they are told, and how late the voice arrives. */
async function connect(authorization) {
  const socket = new WebSocket(String(url).replace("http", "ws"), {
    headers: { Authorization: authorization },
  });
  socket.binaryType = "arraybuffer";
  const person = {
    told: [],
    voices: 0,
    closed: false,
    says: (message) => socket.send(JSON.stringify(message)),
    seals: (channel, to, bytes = new Uint8Array(VOICE_BYTES - 2)) =>
      socket.send(new Uint8Array([channel, to, ...bytes])),
    async hears(t, times = 1) {
      for (let i = 0; i < 1000; i++) {
        const found = person.told.filter((one) => one.t === t);
        if (found.length >= times) return found[times - 1];
        await sleep(10);
      }
      throw new Error(`nobody said ${t}: ${JSON.stringify(person.told)}`);
    },
  };
  socket.onmessage = ({ data }) => {
    if (typeof data === "string") {
      person.told.push(JSON.parse(data));
    } else if (new Uint8Array(data)[0] === 3) {
      person.voices++;
      delays.push(performance.now() - new DataView(data).getFloat64(2));
    }
  };
  const here = setInterval(() => person.says({ t: "here" }), 15_000);
  socket.onclose = () => {
    person.closed = true;
    clearInterval(here);
  };
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = () => reject(new Error(`no entry with ${authorization.split(" ")[0]}`));
  });
  return person;
}

/** The same with a bare socket, which can be cut or left without reading. */
function connectBare(authorization) {
  const headers = {
    Authorization: authorization,
    Connection: "Upgrade",
    Upgrade: "websocket",
    "Sec-WebSocket-Version": "13",
    "Sec-WebSocket-Key": randomBytes(16).toString("base64"),
  };
  const { request } = url.protocol === "https:" ? https : http;
  return new Promise((resolve, reject) => {
    request(url, { headers })
      .on("upgrade", (_, socket) => {
        const person = { socket, text: "", closed: false };
        socket.on("data", (data) => (person.text += data.toString("latin1")));
        socket.on("error", () => {});
        socket.on("close", () => (person.closed = true));
        person.says = (message) => {
          const text = Buffer.from(JSON.stringify(message));
          assert(text.length < 126);
          socket.write(Buffer.from([0x81, 0x80 | text.length, 0, 0, 0, 0, ...text]));
        };
        resolve(person);
      })
      .on("response", ({ statusCode }) => reject(new Error(`no entry: ${statusCode}`)))
      .on("error", reject)
      .end();
  });
}

let calls = 0;
/** Knocks, and the host lets them in. */
async function comeIn(connecting) {
  const person = await connecting;
  person.says({ t: "knock", card: "Y2FyZA" });
  const { call } = await host.hears("knock", ++calls);
  host.says({ t: "admit", call });
  person.id = (await host.hears("joined", calls)).id;
  await sleep(800); // More than 4 at once is taken for a flood.
  return person;
}

const status = async (authorization) =>
  connectBare(authorization).then(
    () => 101,
    (error) => Number(error.message.slice(-3)),
  );
const print = (what, value) => console.info(`${what.padEnd(52)} ${value}`);
const at = (share) => `${delays[Math.floor(delays.length * share)].toFixed(1)} ms`;

// ───────────── The room fills ─────────────

assert.equal(await status(`Door ${door}`), 404);
assert.equal(await status(`Host ${"x".repeat(43)}`), 403);
const host = await connect(`Host ${key}`);
host.says({ t: "open", door });
await host.hears("in");
const guests = [];
for (let i = 0; i < 6; i++) guests.push(await comeIn(connect(`Door ${door}`)));
const unlucky = await comeIn(connectBare(`Door ${door}`));
const [singer, quiet, listener, , flooder, unwelcome] = guests;
assert.equal((await connect(`Door ${door}`).then((one) => one.hears("out"))).why, "full");
print("Inside", (await singer.hears("joined", 6)).id + 1);

// ───────────── A minute of singing, with everything going on ─────────────

host.says({ t: "singer", id: singer.id });
let sung = 0;
const singing = setInterval(() => {
  const voice = Buffer.alloc(VOICE_BYTES - 2);
  voice.writeDoubleBE(performance.now());
  singer.seals(3, 255, voice);
  sung++;
}, 1000 / PER_SECOND);

await sleep(10_000);
const oldDoor = door;
door = secret();
host.says({ t: "put_out", id: unwelcome.id, door });
assert.equal((await unwelcome.hears("out")).why, "put_out");
const { voices } = unwelcome;

await sleep(10_000);
const cutAt = performance.now();
unlucky.socket.destroy();
await host.hears("away");
print("Cut: the others know after", `${(performance.now() - cutAt).toFixed(0)} ms`);
await sleep(3000);
const back = await connect(`Seat ${/"seat":"([\w-]{22})"/.exec(unlucky.text)[1]}`);
assert.equal((await back.hears("in")).you, unlucky.id);
await host.hears("back");
print("Cut: comes back with the same number", unlucky.id);

await sleep(7000);
for (let i = 0; i < 500; i++) flooder.seals(1, 255);
assert.equal((await flooder.hears("out")).why, "rude");
print("Flood of 500 messages", "rude");

await sleep(SECONDS * 1000 - 30_000 - 1000);
clearInterval(singing);
await sleep(1000);
print("Put out: messages after that", unwelcome.voices - voices);
assert.equal(await status(`Door ${oldDoor}`), 404);
for (const one of [host, quiet, listener]) assert.equal(one.voices, sung);
delays.sort((a, b) => a - b);
print("Voice messages, and arrivals", `${sung}, ${delays.length}`);
print("Delay p50, p95, max", `${at(0.5)}, ${at(0.95)}, ${at(0.99999)}`);

// ───────────── Somebody who does not read ─────────────

const slow = await comeIn(connectBare(`Door ${door}`));
slow.socket.pause();
const big = new Uint8Array(4094);
const pausedAt = performance.now();
let sent = 0;
while (host.told.filter((one) => one.t === "away").length < 2 && sent < 2000) {
  host.seals(1, slow.id, big);
  sent++;
  await sleep(1000 / 15);
}
const waited = ((performance.now() - pausedAt) / 1000).toFixed(1);
print("Slow: cut after", `${sent * 4} KB in ${waited} s`);

// ───────────── The end ─────────────

const leftAt = performance.now();
host.says({ t: "leave" });
assert.equal((await quiet.hears("out")).why, "over");
assert.equal(await status(`Door ${door}`), 404);
slow.socket.resume(); // It never answers to the end of the connection, and is cut all the same.
while (!slow.closed) {
  assert(performance.now() - leftAt < 20_000, "the room is still there");
  await sleep(100);
}
print(
  "The end: the last connection is cut after",
  `${((performance.now() - leftAt) / 1000).toFixed(1)} s`,
);
process.exit(0);
