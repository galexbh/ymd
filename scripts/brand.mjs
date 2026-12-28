// Draws every brand file from src/assets/brand/geometry.ts: SVGs, favicons, the app and installer
// images, the extension icons and the mark inlined in the extension pages.
//
//   node scripts/brand.mjs          (rasterizes with Playwright: needs `pnpm e2e:install` once)
//
// src/assets/brand/__tests__/brand.test.ts checks that the SVGs and pages match the geometry.
import { execFileSync } from "node:child_process";
import {
  existsSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  copyFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { ARROW_64, MARK, WORD } from "../src/assets/brand/geometry.ts";

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const at = (rel) => join(ROOT, rel);

// The brand violet is the app's own accent (--accent in both themes); the icon is always violet,
// whatever accent the person picks.
const VIOLET = "#5b3fc4";
const VIOLET_LIGHT = "#a996ff";
const VIOLET_DEEP = "#431aa2";
const VIOLET_SOFT = "#e0dfff";
const INK = { light: "#172024", dark: "#e2e8e9" };

const mark = (grid, fill) => `<path fill="${fill}" fill-rule="evenodd" d="${MARK[grid]}"/>`;
const svg = (viewBox, w, h, body) =>
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${viewBox}" width="${w}" height="${h}" role="img" aria-label="ymd">${body}</svg>\n`;
const lockup = (accent, ink) =>
  svg(
    "0 0 176 64",
    176,
    64,
    `<path style="fill:${accent}" fill-rule="evenodd" d="${MARK[64]}"/><path transform="translate(84 0)" fill="${ink}" d="${WORD}"/>`,
  );

/** The tile for 16 and 24 px: flat violet, white mark, no detail to blur. */
const flatTile = (grid, size = grid) =>
  svg(
    `0 0 ${grid} ${grid}`,
    size,
    size,
    `<rect width="${grid}" height="${grid}" rx="${grid * 0.22}" fill="${VIOLET}"/>${mark(grid, "#fff")}`,
  );

/**
 * The app icon: two glass cards behind the filed one, on a lit violet tile. It is drawn on Apple's
 * 1024 grid (824 tile, 100 margin); `margin` is how much of that margin the output keeps, and
 * `corner` rounds the tile: 0 fills a square that somebody else will crop.
 */
const glassTile = (size, margin = 100, corner = 185) => {
  const stop = (offset, color, opacity = 1) =>
    `<stop offset="${offset}" stop-color="${color}" stop-opacity="${opacity}"/>`;
  const down = (id, stops, extra = 'x1="0" y1="0" x2="0" y2="1"') =>
    `<linearGradient id="${id}" ${extra}>${stops}</linearGradient>`;
  const card = ([x, y, w, h, r], opacity) =>
    `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="url(#glass)" opacity="${opacity}"/>` +
    `<rect x="${x + 0.35}" y="${y + 0.35}" width="${w - 0.7}" height="${h - 0.7}" rx="${r - 0.35}" fill="none" stroke="url(#edge)" stroke-width="0.7"/>`;
  const start = 100 - margin;
  const side = 824 + margin * 2;
  return svg(
    `${start} ${start} ${side} ${side}`,
    size,
    size,
    `<defs>${down("bg", stop(0, VIOLET_LIGHT) + stop(0.5, VIOLET) + stop(1, VIOLET_DEEP), 'x1="0.1" y1="0" x2="0.9" y2="1"')}` +
      down("rim", stop(0, "#fff", 0.65) + stop(0.35, "#fff", 0.08) + stop(1, "#fff", 0.12)) +
      down("glass", stop(0, "#fff") + stop(1, "#fff", 0.45)) +
      down("edge", stop(0, "#fff", 0.95) + stop(0.6, "#fff", 0.18) + stop(1, "#fff", 0.35)) +
      down("paper", stop(0, "#fff") + stop(1, VIOLET_SOFT)) +
      down(
        "ink",
        stop(0, VIOLET) + stop(1, VIOLET_DEEP),
        'gradientUnits="userSpaceOnUse" x1="0" y1="30" x2="0" y2="54"',
      ) +
      `<clipPath id="behind"><rect width="64" height="12.5"/></clipPath>` +
      `<filter id="lift" x="-20%" y="-20%" width="140%" height="150%"><feDropShadow dx="0" dy="1.4" stdDeviation="1.8" flood-color="${VIOLET_DEEP}" flood-opacity="0.45"/></filter></defs>` +
      `<rect x="100" y="100" width="824" height="824" rx="${corner}" fill="url(#bg)"/>` +
      (corner
        ? `<rect x="104" y="104" width="816" height="816" rx="${corner - 4}" fill="none" stroke="url(#rim)" stroke-width="8"/>`
        : "") +
      `<g transform="translate(224 224) scale(9)">` +
      `<g clip-path="url(#behind)">${card([18, 3, 28, 14, 4], 0.34)}</g>` +
      card([12, 12.5, 40, 18, 6], 0.58) +
      `<rect x="6" y="24" width="52" height="35" rx="8" fill="url(#paper)" filter="url(#lift)"/>` +
      `<path fill="url(#ink)" d="${ARROW_64}"/></g>`,
  );
};

// ---- vector files
const write = (rel, content) => {
  writeFileSync(at(rel), content);
  console.info(rel);
};
write("src/assets/brand/isotype.svg", svg("0 0 64 64", 64, 64, mark(64, "currentColor")));
write("src/assets/brand/isotype-24.svg", svg("0 0 24 24", 24, 24, mark(24, "currentColor")));
write("src/assets/brand/isotype-16.svg", svg("0 0 16 16", 16, 16, mark(16, "currentColor")));
write("src/assets/brand/logotype.svg", lockup(`var(--accent, ${VIOLET})`, "currentColor"));
write("public/favicon.svg", flatTile(16));
for (const [scheme, accent] of [
  ["light", VIOLET],
  ["dark", VIOLET_LIGHT],
]) {
  write(`docs/assets/ymd-isotype-${scheme}.svg`, svg("0 0 64 64", 64, 64, mark(64, accent)));
}

// ---- the mark inlined in the extension pages: <path data-mark="16|24|64" … d="…" />
for (const page of ["extension/popup.html", "extension/welcome.html"]) {
  let found = 0;
  const html = readFileSync(at(page), "utf8").replace(
    /(<path\s+data-mark="(16|24|64)"[^>]*?\sd=")[^"]*/g,
    (_, head, grid) => (found++, head + MARK[grid]),
  );
  if (!found) throw new Error(`${page}: no <path data-mark="…">`);
  write(page, html);
}

// ---- raster files
const require = createRequire(import.meta.url);
const { chromium } = require("@playwright/test");
const browser = await chromium.launch();

async function picture(doc, size, options) {
  const page = await browser.newPage({ viewport: { width: size, height: size } });
  await page.setContent(`<!doctype html><style>body{margin:0}svg{display:block}</style>${doc}`);
  const buffer = await page.locator("svg").screenshot(options);
  await page.close();
  return buffer;
}
const png = (doc, size) => picture(doc, size, { omitBackground: true });

/** NSIS reads 24-bit BMPs only: bottom-up rows padded to 4 bytes. */
async function bmp(rel, w, h, body) {
  const page = await browser.newPage({ viewport: { width: w, height: h } });
  await page.setContent(`<!doctype html><style>body{margin:0}svg{display:block}</style>${body}`);
  const shot = (await page.screenshot()).toString("base64");
  const rgba = await page.evaluate(
    async ([data, width, height]) => {
      const image = new globalThis.Image();
      image.src = `data:image/png;base64,${data}`;
      await image.decode();
      const canvas = globalThis.document.createElement("canvas");
      canvas.width = width;
      canvas.height = height;
      const g = canvas.getContext("2d");
      g.drawImage(image, 0, 0);
      return Array.from(g.getImageData(0, 0, width, height).data);
    },
    [shot, w, h],
  );
  await page.close();
  const row = Math.ceil((w * 3) / 4) * 4;
  const out = Buffer.alloc(54 + row * h);
  out.write("BM", 0);
  out.writeUInt32LE(out.length, 2);
  out.writeUInt32LE(54, 10);
  out.writeUInt32LE(40, 14);
  out.writeInt32LE(w, 18);
  out.writeInt32LE(h, 22);
  out.writeUInt16LE(1, 26);
  out.writeUInt16LE(24, 28);
  out.writeUInt32LE(row * h, 34);
  out.writeInt32LE(2835, 38);
  out.writeInt32LE(2835, 42);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const s = ((h - 1 - y) * w + x) * 4;
      const d = 54 + y * row + x * 3;
      out[d] = rgba[s + 2];
      out[d + 1] = rgba[s + 1];
      out[d + 2] = rgba[s];
    }
  }
  write(rel, out);
}

try {
  // The 1024 master, then every size Tauri bundles. `tauri icon` also draws mobile icons, so it
  // runs in a temporary folder and only the files this repo already tracks are copied back.
  write("src-tauri/icons/app-icon.png", await png(glassTile(1024), 1024));
  const tmp = mkdtempSync(join(tmpdir(), "ymd-icons-"));
  try {
    const cli = require.resolve("@tauri-apps/cli/tauri.js");
    execFileSync(process.execPath, [cli, "icon", at("src-tauri/icons/app-icon.png"), "-o", tmp], {
      cwd: ROOT,
      stdio: ["ignore", "ignore", "inherit"],
    });
    for (const name of readdirSync(at("src-tauri/icons"))) {
      if (existsSync(join(tmp, name))) copyFileSync(join(tmp, name), at(`src-tauri/icons/${name}`));
    }
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }

  // Windows draws icons edge to edge and small: flat drawings at 16 and 24, a thin margin above.
  const ico = [];
  for (const size of [16, 24, 32, 48, 256]) {
    ico.push([size, await png(size <= 24 ? flatTile(size) : glassTile(size, 8), size)]);
  }
  write("src-tauri/icons/32x32.png", ico[2][1]);
  const head = Buffer.alloc(6 + 16 * ico.length);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(ico.length, 4);
  let offset = head.length;
  ico.forEach(([size, data], i) => {
    const e = 6 + 16 * i;
    head[e] = head[e + 1] = size % 256;
    head.writeUInt16LE(1, e + 4);
    head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(data.length, e + 8);
    head.writeUInt32LE(offset, e + 12);
    offset += data.length;
  });
  write("src-tauri/icons/icon.ico", Buffer.concat([head, ...ico.map(([, data]) => data)]));

  // Installer art. The header sits on NSIS's own white bar; the sidebar is the app's lit ground.
  const place = (doc, x, y, w, h) =>
    doc.replace(/ width="\d+" height="\d+"/, ` x="${x}" y="${y}" width="${w}" height="${h}"`);
  const art = (w, h, body) =>
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`;
  await bmp(
    "src-tauri/icons/nsis-header.bmp",
    150,
    57,
    art(
      150,
      57,
      `<rect width="150" height="57" fill="#fff"/>${place(lockup(VIOLET, INK.light), 12, 12, 91, 33)}`,
    ),
  );
  const glow = (id, cx, cy, r, opacity) =>
    `<radialGradient id="${id}" gradientUnits="userSpaceOnUse" cx="${cx}" cy="${cy}" r="${r}"><stop offset="0" stop-color="${VIOLET}" stop-opacity="${opacity}"/><stop offset="1" stop-color="${VIOLET}" stop-opacity="0"/></radialGradient>`;
  const word = `<path transform="translate(47 172) scale(0.76)" fill="${INK.light}" d="${WORD}"/>`;
  await bmp(
    "src-tauri/icons/nsis-sidebar.bmp",
    164,
    314,
    art(
      164,
      314,
      `<defs>${glow("a", 10, 10, 190, 0.34)}${glow("b", 160, 310, 180, 0.24)}</defs><rect width="164" height="314" fill="#eef1f2"/><rect width="164" height="314" fill="url(#a)"/><rect width="164" height="314" fill="url(#b)"/>${place(glassTile(96, 8), 34, 66, 96, 96)}${word}`,
    ),
  );

  // The bot of the Telegram add-on. Telegram crops it to a circle and only takes a JPEG.
  write(
    "src-tauri/core/src/telegram/bot.jpg",
    await picture(glassTile(512, 0, 0), 512, { type: "jpeg", quality: 88 }),
  );

  // Extension: the toolbar shows 16 and 32; 128 (store, extensions page) keeps a small margin.
  write("extension/icons/icon-16.png", await png(flatTile(16), 16));
  write("extension/icons/icon-32.png", await png(glassTile(32, 0), 32));
  write("extension/icons/icon-48.png", await png(glassTile(48, 0), 48));
  write("extension/icons/icon-128.png", await png(glassTile(128, 59), 128));
} finally {
  await browser.close();
}
