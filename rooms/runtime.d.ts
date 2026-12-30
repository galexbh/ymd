// What `server.js` uses of the Cloudflare runtime and is not in the types of the browser.

declare const WebSocketPair: new () => { 0: WebSocket; 1: WebSocket };

interface WebSocket {
  accept(): void;
}

interface ResponseInit {
  webSocket?: WebSocket;
}

interface SubtleCrypto {
  timingSafeEqual(a: BufferSource, b: BufferSource): boolean;
}
