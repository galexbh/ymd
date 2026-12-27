---
title: Arquitectura
description: Módulos de Rust, frontend, contrato IPC y backend simulado.
tableOfContents: false
---

ymd es una aplicación [Tauri 2](https://v2.tauri.app/): un backend en Rust (`src-tauri/`) y una interfaz en React 19 y TypeScript (`src/`) que se comunican por IPC.

<figure class="archify-figure">
  <iframe data-archify="/ymd/diagramas/arquitectura.html" title="Diagrama de arquitectura de ymd" loading="lazy"></iframe>
  <figcaption>Cómo viaja un enlace desde la interfaz hasta yt-dlp, y dónde guarda ymd cada cosa. <a href="/ymd/diagramas/arquitectura.html" target="_blank" rel="noopener">Abrir el diagrama interactivo</a></figcaption>
</figure>

| Ruta         | Contenido                                                             |
| ------------ | --------------------------------------------------------------------- |
| `src/`       | Interfaz (React 19, TypeScript, Vite, zustand, i18next)               |
| `src-tauri/` | Backend (Rust, Tauri 2): cola, dependencias, autenticación, historial |
| `extension/` | Extensión ymd Cookies (Manifest V3)                                   |
| `e2e/`       | Tests end-to-end (Playwright)                                         |
| `website/`   | Este sitio de documentación (Astro Starlight)                         |

## Backend (`src-tauri/src/`)

- **`model.rs`**: todos los tipos del IPC (serde, camelCase). Es la fuente de verdad del contrato.
- **`commands/`**: capa fina de `#[tauri::command]` (dependencias, trabajos, historial, ajustes, autenticación, diagnóstico). La interfaz nunca pasa rutas para abrir: `open_item` recibe un id o una carpeta conocida y busca la ruta en Rust.
- **`deps/`**: herramientas gestionadas.
  - `catalog.rs`: datos puros; qué archivo descargar por sistema y arquitectura, y cómo verificarlo.
  - `manager.rs`: descarga, verificación SHA-256, reemplazo atómico y cancelación. `download.rs` corta una descarga que trae más bytes de los previstos.
  - `transcriber.rs`, `translator.rs` y `separator.rs`: los programas y modelos de los add-ons, con su tamaño y su suma fijos.
  - `jsruntime.rs`: detección de Node (el gestionado primero), Deno, Bun y QuickJS; `nodejs.rs`: la última LTS de Node desde `nodejs.org/dist/index.json`.
- **`ytdlp/`**: integración con yt-dlp.
  - `args.rs`: construye la lista argv (función pura, con snapshots de `insta`).
  - `progress.rs`: interpreta las marcas de progreso de la salida estándar.
  - `errors.rs`: traduce stderr a un `ErrorCode` (ver [Solución de problemas](/ymd/solucion-de-problemas/)).
  - `probe.rs`: convierte la salida de `-J` en la ficha del enlace. `run.rs`: una ejecución corta, con límite de tiempo y cancelación.
- **`jobs.rs`**: la cola FIFO, con un límite de descargas simultáneas (1 a 8); cancelar mata el árbol de procesos. `jobs/run.rs` ejecuta cada descarga y `jobs/names.rs` le da su nombre final. Ver el [ciclo de una descarga](#ciclo-de-una-descarga).
- **`history.rs`**: el catálogo, en SQLite.
- **`addon/`**: lo que comparten los add-ons. `program.rs` ejecuta su programa con prioridad baja, lo lee línea a línea, con límites, y lo cierra; `media.rs` mide la duración con ffprobe y saca el audio con ffmpeg; `files.rs` guarda el resultado junto al original sin pisar nada.
- **`transcribe/`**: subtítulos y texto de un archivo del catálogo, uno a la vez y fuera de la cola de descargas.
  - `captions.rs`: elige la pista y la pide con yt-dlp, sin reintentos.
  - `engine.rs`: sin subtítulos, ejecuta [ymd-transcribe](https://github.com/galexbh/ymd-transcribe) y lee lo que oye. Su `PROTOCOL.md` describe la conversación.
  - `translate.rs`: lo mismo con [ymd-translate](https://github.com/galexbh/ymd-translate), frase a frase. `sentences.rs` junta los subtítulos en frases y reparte la traducción en el mismo tramo.
  - `cues.rs`: convierte `json3`, VTT, SRT o las palabras oídas en los dos archivos; `files.rs` les da nombre.
- **`separate/`**: la voz y la música de un archivo del catálogo, por turnos con las transcripciones.
  - `engine.rs`: ejecuta [ymd-separate](https://github.com/galexbh/ymd-separate) y comprueba lo que devuelve. Su `PROTOCOL.md` describe la conversación.
  - `media.rs`: hace los archivos con ffmpeg, con las etiquetas y la carátula del original. `names.rs` les da nombre, y por él reconoce lo que un archivo ya tiene hecho.
- **`settings.rs`**: ajustes en JSON, saneados al leer.
- **`auth/`**: navegadores y perfiles, cookies, llavero del sistema, ayudante `--netrc-cmd`, y el host nativo del [puente de cookies](/ymd/desarrollo/puente-de-cookies/) con su registro en los navegadores.
- **`diagnostics/`**: registros locales en JSON, sin datos sensibles, su retención y el zip de **Exportar diagnóstico**. Nada se envía por red.
- **`tray.rs`** (icono de la bandeja), **`open_url.rs`** (enlaces que llegan de **Descargar con ymd**) y **`timers.rs`** (tareas periódicas que respetan la suspensión del equipo).
- **`paths.rs`**, **`process.rs`** (procesos sin consola, en su propio grupo), **`state.rs`**.

## Ciclo de una descarga

Cada trabajo de la cola pasa por estas etapas (`JobStage` en `model.rs`). Uniendo y Procesando solo aparecen cuando hacen falta. Pausar funciona en cualquier etapa sin terminar; al reanudar, el trabajo vuelve al frente de la cola.

<figure class="archify-figure">
  <iframe data-archify="/ymd/diagramas/ciclo-de-descarga.html" title="Diagrama de estados de una descarga" loading="lazy"></iframe>
  <figcaption>Reintentar no revive el trabajo: encola uno nuevo con la misma petición. <a href="/ymd/diagramas/ciclo-de-descarga.html" target="_blank" rel="noopener">Abrir el diagrama interactivo</a></figcaption>
</figure>

## Frontend (`src/`)

- **`ipc/`**: `types.ts` (espejo de `model.rs`), `commands.ts` (el único sitio que llama a `invoke`), `events.ts` (`listen` tipado) y `mock/` (backend simulado).
- **`screens/`**: Recibir, Registro, Catálogo, Dependencias, Add-ons, Ajustes y la pantalla de inicio.
- **`app/`**: ventana principal, arranque, atajos y avisos.
- **`ui/`**: componentes primitivos. **`store/`**: estado con zustand. **`theme/`** y **`styles/`**: tokens de diseño y temas. **`i18n/`**: textos en español e inglés.
- **`data/`**: lista de sitios compatibles, generada por `scripts/gen-supported-sites.mjs`. **`shared/`**: código que también usa la extensión.

## Contrato IPC

Un comando o evento del IPC abarca estas piezas:

1. `src-tauri/src/model.rs`: tipos serde (camelCase).
2. `src-tauri/src/commands/*.rs`: el `#[tauri::command]` y su registro en `lib.rs`.
3. `src/ipc/types.ts`: el espejo TypeScript de los tipos.
4. `src/ipc/commands.ts` (o `events.ts`): el wrapper tipado.
5. `src/ipc/mock/backend.ts`: su implementación en el backend simulado; si falta, el modo mock y los tests fallan con `unhandled command`.
6. Tests: Rust para la lógica, un test del mock y los de la pantalla que lo use.

## Backend simulado

`src/ipc/mock/` implementa todo el contrato en memoria. Lo usan `pnpm dev:mock`, los tests de Vitest y los e2e de Playwright.

```ts
import { installMockBackend } from "../ipc/mock";
const be = installMockBackend({ scenario: "first-run", clock: "manual" });
// ... renderizar, hacer clic en "Instalar" ...
await be.manualClock.advanceAsync(2000);
```

`src/test/setup.ts` limpia el DOM y el backend después de cada test. Los escenarios y las URL que simulan errores están en [Modo mock](/ymd/desarrollo/contribuir/#modo-mock). En Rust, los tests de integración usan [un yt-dlp falso](/ymd/desarrollo/tests-y-ci/#el-yt-dlp-falso).
