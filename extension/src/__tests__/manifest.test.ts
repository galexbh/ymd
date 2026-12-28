import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { storeManifest } from "../lib/store-manifest";
import { EXTENSION_DIR } from "../test/chrome-fake";

const manifest = JSON.parse(readFileSync(resolve(EXTENSION_DIR, "manifest.json"), "utf8")) as {
  key: string;
  [k: string]: unknown;
};
// Published in the bridge contract (desarrollo/puente-de-cookies.md, in both languages, in the
// ymd-web repository, whose tests compare it with this manifest). ymd, the installers and the
// native host only know this extension: neither value can change.
const PUBLISHED_ID = "gicaphbpepkphmeciigjhdpnbcaflfgd";
const PUBLISHED_KEY_SHA256 = "0179e061835ac82d47002be94a483ca9fc190ca042cf9ebbe21d9e92165fe962";

/** Chrome's extension ID: sha256 of the SPKI DER, first 16 bytes, each nibble mapped 0-f → a-p. */
function extensionId(base64Key: string): string {
  const digest = createHash("sha256").update(Buffer.from(base64Key, "base64")).digest();
  return [...digest.subarray(0, 16).toString("hex")]
    .map((h) => String.fromCharCode("a".charCodeAt(0) + parseInt(h, 16)))
    .join("");
}

describe("manifest", () => {
  it("keeps the key and the ID published in the bridge contract", () => {
    expect(extensionId(manifest.key)).toBe(PUBLISHED_ID);
    expect(createHash("sha256").update(manifest.key).digest("hex")).toBe(PUBLISHED_KEY_SHA256);
  });

  it("asks for the documented permissions and nothing more", () => {
    expect(manifest).toMatchObject({
      manifest_version: 3,
      name: "ymd Cookies",
      version: "1.5.0",
      default_locale: "es",
      permissions: ["cookies", "nativeMessaging", "storage", "alarms", "contextMenus", "activeTab"],
      host_permissions: ["*://*.youtube.com/*"],
      optional_host_permissions: ["*://*/*"],
      background: { service_worker: "background.js", type: "module" },
      action: { default_popup: "popup.html" },
    });
  });

  it("declares the Alt+Shift+Y shortcut, which needs no permission", () => {
    expect(manifest.commands).toEqual({
      "download-page": {
        suggested_key: { default: "Alt+Shift+Y" },
        description: "__MSG_commandDownload__",
      },
    });
    expect(manifest.permissions).not.toContain("commands");
  });

  it("presets only YouTube; every other site is optional, granted when the person adds it", () => {
    expect(manifest.host_permissions).toEqual(["*://*.youtube.com/*"]);
    expect(manifest.optional_host_permissions).toEqual(["*://*/*"]);
  });

  it("the store package drops the key and the preset site, and nothing else", () => {
    const store = storeManifest(manifest);
    expect(store).not.toHaveProperty("key");
    expect(store).not.toHaveProperty("host_permissions");
    const { key: _key, host_permissions: _hosts, ...rest } = manifest;
    expect(store).toEqual(rest);
    expect(manifest.key).toBeDefined(); // the input is left alone
  });

  it("lets no other extension or web page connect to it", () => {
    expect(manifest.externally_connectable).toEqual({ ids: [] });
    expect(manifest).not.toHaveProperty("web_accessible_resources");
    expect(manifest).not.toHaveProperty("content_scripts");
  });

  it("locks its pages down to its own files", () => {
    const csp = (manifest.content_security_policy as { extension_pages: string }).extension_pages;
    const directives = Object.fromEntries(
      csp.split(";").map((d) => {
        const [name, ...values] = d.trim().split(/\s+/);
        return [name, values.join(" ")];
      }),
    );
    expect(directives).toMatchObject({
      "default-src": "'none'",
      "script-src": "'self'",
      "connect-src": "'none'",
      "object-src": "'none'",
      "base-uri": "'none'",
      "frame-ancestors": "'none'",
    });
    expect(csp).not.toMatch(/unsafe|https?:|\*/);
  });
});
