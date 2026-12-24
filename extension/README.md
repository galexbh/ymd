# ymd Cookies

Extensión para navegadores Chromium (Manifest V3) que entrega a ymd, en este mismo equipo, las
cookies de los sitios que tú elijas. Así ymd descarga con tu sesión sin leer la base de cookies del
navegador.

- **Instalarla y usarla**, qué envía y privacidad: [guía de la extensión](https://galexbh.github.io/ymd/cookies/extension/).
- **Contrato con ymd:** [Protocolo del puente de cookies](https://galexbh.github.io/ymd/desarrollo/puente-de-cookies/)
  (fuente: [`puente-de-cookies.md`](../website/src/content/docs/desarrollo/puente-de-cookies.md)).
- **Ficha de la Chrome Web Store:** [`STORE.md`](STORE.md).

## Dos paquetes

|                    | Incluido en ymd                                 | Chrome Web Store                   |
| ------------------ | ----------------------------------------------- | ---------------------------------- |
| Se genera con      | `pnpm ext:build` / `pnpm ext:zip`               | `pnpm ext:zip:store`               |
| ID                 | `gicaphbpepkphmeciigjhdpnbcaflfgd` (`key` fija) | `hhojlkpllmndkaolmebblijfcjkjpdpi` |
| Sitios al instalar | `youtube.com`, con el permiso en el manifiesto  | ninguno                            |

ymd solo acepta mensajes de esos dos IDs. `src/lib/store-manifest.ts` quita la `key` y el permiso de
YouTube para la tienda; los sitios de serie salen del manifiesto (`presetDomains` en
`src/lib/domains.ts`). Al instalarse, los dos abren `welcome.html`.

## Desarrollo

```sh
pnpm ext:build   # extension/dist
pnpm ext:test    # Vitest con un chrome.* falso (src/test/chrome-fake.ts)
pnpm ext:lint    # Oxlint + tsc
pnpm ext:zip     # extension/ymd-cookies-extension.zip (ignorado por git)
pnpm ext:e2e     # Playwright: Chromium real + host nativo falso (requiere ext:build)
```

- `src/background.ts` y `src/popup.ts` son solo puntos de entrada; la lógica vive en `src/lib/`
  y recibe `chrome` como dependencia.
- El popup usa los tokens de la app (`src/styles/tokens.css` y `base.css`) y sigue el tema del
  sistema.
- Los textos están en `_locales/es` y `_locales/en`, con las mismas claves (hay una prueba).
- Los íconos y el símbolo de las páginas salen de `src/assets/brand/geometry.ts` con `node scripts/brand.mjs`.
- El e2e registra un host falso: en Windows con una clave temporal en
  `HKCU\Software\Chromium\NativeMessagingHosts` (se restaura al terminar); en Linux y macOS en
  la carpeta `NativeMessagingHosts` del perfil de prueba y del usuario de Chromium.
