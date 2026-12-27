---
title: Architecture
description: Rust modules, frontend, IPC contract and mock backend.
tableOfContents: false
---

ymd is a [Tauri 2](https://v2.tauri.app/) app: a Rust backend (`src-tauri/`) and a React 19 + TypeScript UI (`src/`) talking over IPC.

<figure class="archify-figure">
  <iframe data-archify="/ymd/diagramas/en/architecture.html" title="ymd architecture diagram" loading="lazy"></iframe>
  <figcaption>How a link travels from the interface to yt-dlp, and where ymd keeps each thing. <a href="/ymd/diagramas/en/architecture.html" target="_blank" rel="noopener">Open the interactive diagram</a></figcaption>
</figure>

| Path         | Contents                                                              |
| ------------ | --------------------------------------------------------------------- |
| `src/`       | UI (React 19, TypeScript, Vite, zustand, i18next)                     |
| `src-tauri/` | Backend (Rust, Tauri 2): queue, dependencies, authentication, history |
| `extension/` | ymd Cookies extension (Manifest V3)                                   |
| `e2e/`       | End-to-end tests (Playwright)                                         |
| `website/`   | This documentation site (Astro Starlight)                             |

## Backend (`src-tauri/src/`)

- **`model.rs`**: every IPC type (serde, camelCase). The source of truth of the contract.
- **`commands/`**: a thin `#[tauri::command]` layer (dependencies, jobs, history, settings, auth, diagnostics). The interface never passes a path to open: `open_item` takes an id or a known folder and looks the path up in Rust.
- **`deps/`**: managed tools.
  - `catalog.rs`: pure data; which asset to download per OS and architecture, and how to verify it.
  - `manager.rs`: download, SHA-256 verification, atomic swap and cancellation. `download.rs` cuts off a download that brings more bytes than expected.
  - `transcriber.rs`, `translator.rs` and `separator.rs`: the programs and models of the add-ons, with their size and checksum pinned.
  - `jsruntime.rs`: Node (managed first), Deno, Bun and QuickJS detection; `nodejs.rs`: the latest Node LTS from `nodejs.org/dist/index.json`.
- **`ytdlp/`**: yt-dlp integration.
  - `args.rs`: builds the argv list (a pure function, with `insta` snapshots).
  - `progress.rs`: parses the progress markers on standard output.
  - `errors.rs`: maps stderr to an `ErrorCode` (see [Troubleshooting](/ymd/en/solucion-de-problemas/)).
  - `probe.rs`: turns `-J` output into the link's card. `run.rs`: one short run, with a time limit and cancellation.
- **`jobs.rs`**: the FIFO queue, with a limit on simultaneous downloads (1 to 8); cancel kills the process tree. `jobs/run.rs` runs each download and `jobs/names.rs` gives it its final name. See the [download lifecycle](#download-lifecycle).
- **`history.rs`**: the catalog, in SQLite.
- **`addon/`**: what the add-ons share. `program.rs` runs their program with low priority, reads it line by line, with limits, and closes it; `media.rs` measures the length with ffprobe and takes the audio out with ffmpeg; `files.rs` saves the result next to the original without overwriting anything.
- **`transcribe/`**: captions and text of a file in the catalog, one at a time and outside the download queue.
  - `captions.rs`: picks the track and asks yt-dlp for it, without retries.
  - `engine.rs`: without captions, runs [ymd-transcribe](https://github.com/galexbh/ymd-transcribe) and reads what it hears. Its `PROTOCOL.md` describes the conversation.
  - `translate.rs`: the same with [ymd-translate](https://github.com/galexbh/ymd-translate), sentence by sentence. `sentences.rs` joins the captions into sentences and spreads the translation over the same stretch.
  - `cues.rs`: turns `json3`, VTT, SRT or the words that were heard into the two files; `files.rs` names them.
- **`separate/`**: the voice and the music of a file in the catalog, taking turns with the transcripts.
  - `engine.rs`: runs [ymd-separate](https://github.com/galexbh/ymd-separate) and checks what it gives back. Its `PROTOCOL.md` describes the conversation.
  - `media.rs`: makes the files with ffmpeg, with the tags and the cover of the original. `names.rs` names them, and that is how it knows what a file has already.
- **`settings.rs`**: JSON settings, sanitized on read.
- **`auth/`**: browsers and profiles, cookies, system keychain, the `--netrc-cmd` helper, and the [cookie bridge](/ymd/en/desarrollo/puente-de-cookies/) native host with its browser registration.
- **`diagnostics/`**: local JSON logs without sensitive data, their retention and the **Export diagnostics** zip. Nothing is sent over the network.
- **`tray.rs`** (tray icon), **`open_url.rs`** (links arriving from **Download with ymd**) and **`timers.rs`** (periodic tasks that cope with the computer sleeping).
- **`paths.rs`**, **`process.rs`** (console-less processes in their own group), **`state.rs`**.

## Download lifecycle

Every queued job goes through these stages (`JobStage` in `model.rs`). Merging and Processing only show up when needed. Pausing works at any unfinished stage; resuming puts the job back at the front of the queue.

<figure class="archify-figure">
  <iframe data-archify="/ymd/diagramas/en/download-lifecycle.html" title="Download state diagram" loading="lazy"></iframe>
  <figcaption>Retry doesn't revive the job: it enqueues a new one with the same request. <a href="/ymd/diagramas/en/download-lifecycle.html" target="_blank" rel="noopener">Open the interactive diagram</a></figcaption>
</figure>

## Frontend (`src/`)

- **`ipc/`**: `types.ts` (mirror of `model.rs`), `commands.ts` (the only place that calls `invoke`), `events.ts` (typed `listen`) and `mock/` (fake backend).
- **`screens/`**: Receive, Ledger, Catalog, Dependencies, Add-ons, Settings and the welcome screen.
- **`app/`**: main window, start-up, shortcuts and notices.
- **`ui/`**: primitive components. **`store/`**: zustand state. **`theme/`** and **`styles/`**: design tokens and themes. **`i18n/`**: Spanish and English strings.
- **`data/`**: the supported-sites list, generated by `scripts/gen-supported-sites.mjs`. **`shared/`**: code the extension uses too.

## IPC contract

An IPC command or event spans these pieces:

1. `src-tauri/src/model.rs`: serde types (camelCase).
2. `src-tauri/src/commands/*.rs`: the `#[tauri::command]` and its registration in `lib.rs`.
3. `src/ipc/types.ts`: the TypeScript mirror of the types.
4. `src/ipc/commands.ts` (or `events.ts`): the typed wrapper.
5. `src/ipc/mock/backend.ts`: its fake-backend implementation; without it, mock mode and tests fail with `unhandled command`.
6. Tests: Rust for the logic, a mock test and the tests of the screen that uses it.

## Mock backend

`src/ipc/mock/` implements the whole contract in memory. `pnpm dev:mock`, the Vitest tests and the Playwright e2e tests all use it.

```ts
import { installMockBackend } from "../ipc/mock";
const be = installMockBackend({ scenario: "first-run", clock: "manual" });
// ... render, click "Install" ...
await be.manualClock.advanceAsync(2000);
```

`src/test/setup.ts` resets the DOM and the backend after every test. The scenarios and the URLs that simulate errors are in [Mock mode](/ymd/en/desarrollo/contribuir/#mock-mode). On the Rust side, integration tests use [a fake yt-dlp](/ymd/en/desarrollo/tests-y-ci/#the-fake-yt-dlp).
