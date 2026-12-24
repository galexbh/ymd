# Contribuir a ymd

> [English below](#contributing-to-ymd).

**Todo cambio entra con tests, y CI debe estar en verde.** Si un test falla por algo que no
tocaste, se arregla o se reporta; no se desactiva.

## Empezar

Requisitos: Node 24+, Rust estable (`rustup`) y, en Linux, los
[prerrequisitos de Tauri 2](https://v2.tauri.app/start/prerequisites/).

```sh
corepack enable      # una vez; desde Node 25 corepack no viene incluido: npm install -g corepack
pnpm install
pnpm tauri dev       # app completa
pnpm dev:mock        # solo la interfaz, con un backend simulado
```

Antes de abrir un PR: `pnpm check && pnpm test:rust && pnpm lint:rust`.

## La guía completa

Está en el sitio de documentación:

- [Contribuir](https://galexbh.github.io/ymd/desarrollo/contribuir/): modo mock, comandos y requisitos para fusionar.
- [Arquitectura](https://galexbh.github.io/ymd/desarrollo/arquitectura/): módulos y cómo añadir un comando IPC.
- [Tests y CI](https://galexbh.github.io/ymd/desarrollo/tests-y-ci/): dónde va cada test, el yt-dlp falso y los workflows.
- [Casos de borde](https://galexbh.github.io/ymd/desarrollo/casos-de-borde/): problemas reales, con su causa y su arreglo.
- [Releases](https://galexbh.github.io/ymd/desarrollo/releases/): cómo se publica y se firma una versión.

Para cambios visuales, lee también [`docs/PRODUCT.md`](../docs/PRODUCT.md) y
[`docs/DESIGN.md`](../docs/DESIGN.md).

## Commits

Mensajes en imperativo y concisos («Add cookie snapshot command»). Si una IA escribió o coescribió
el cambio, añade al final la línea de atribución:

```
Co-Authored-By: Claude <noreply@anthropic.com>
```

---

# Contributing to ymd

**Every change ships with tests, and CI must be green.** If a test fails because of something you
didn't touch, fix it or report it; don't disable it.

Requirements: Node 24+, stable Rust (`rustup`) and, on Linux, the
[Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
corepack enable      # once; Node 25+ doesn't bundle corepack: npm install -g corepack
pnpm install
pnpm tauri dev       # full app
pnpm dev:mock        # UI only, with a fake backend
```

Before opening a PR: `pnpm check && pnpm test:rust && pnpm lint:rust`.

The full guide is on the documentation site:
[Contributing](https://galexbh.github.io/ymd/en/desarrollo/contribuir/),
[Architecture](https://galexbh.github.io/ymd/en/desarrollo/arquitectura/),
[Tests and CI](https://galexbh.github.io/ymd/en/desarrollo/tests-y-ci/),
[Edge cases](https://galexbh.github.io/ymd/en/desarrollo/casos-de-borde/) and
[Releases](https://galexbh.github.io/ymd/en/desarrollo/releases/). For visual changes, also read
[`docs/PRODUCT.md`](../docs/PRODUCT.md) and [`docs/DESIGN.md`](../docs/DESIGN.md).

Commit messages are short and imperative. Add an AI co-author trailer to commits written with an
AI assistant.
