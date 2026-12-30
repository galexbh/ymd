// A stand-in for the server of the rooms, with the same exports: it has no rooms.
import { DurableObject } from "cloudflare:workers";

const VERSION = 1;

export class Room extends DurableObject {}

export default {
  fetch(request) {
    const { pathname } = new URL(request.url);
    if (pathname === "/v1") return Response.json({ ymd: "rooms", version: VERSION });
    return new Response(null, { status: 404 });
  },
};
