<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/ymd-isotype-dark.svg">
  <img src="docs/assets/ymd-isotype-light.svg" alt="" width="96">
</picture>

<h1>ymd</h1>

<p><strong>Paste a link and keep the video or music on your computer.</strong><br>No terminal, no flags, and your own session when a video needs it.</p>

[![CI](https://github.com/Sakuori/ymd/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Sakuori/ymd/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Sakuori/ymd?display_name=tag&sort=semver)](https://github.com/Sakuori/ymd/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Platforms: Windows, macOS and Linux](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)
[![Documentation](https://img.shields.io/badge/docs-ymd.galexbh.dev-5b3fc4)](https://ymd.galexbh.dev/en/)

[**Download**](https://ymd.galexbh.dev/en/descargar/) ·
[Try it in your browser](https://ymd.galexbh.dev/en/probar/) ·
[Documentation](https://ymd.galexbh.dev/en/) ·
[Contributing](.github/CONTRIBUTING.md) ·
[Español](docs/README.es.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshot-receive-en-dark.webp">
  <img src="docs/assets/screenshot-receive-en-light.webp" alt="ymd's Receive screen: the card of a pasted video, with one download in progress and one finished">
</picture>

ymd is a free desktop app for Windows, macOS and Linux, built on [yt-dlp](https://github.com/yt-dlp/yt-dlp). It installs the tools it needs, keeps them up to date and remembers everything you download.

## Features

**Download**

- **Video and audio:** MP4, MKV or WebM up to the quality you choose, or audio only in MP3, M4A, Opus or FLAC.
- **Playlists:** whole or just the entries you pick. Paste one again and only the missing ones are selected.
- **Sections:** keep only the part of a video you need.
- **Queue:** several downloads at once, with progress, speed and time left. Pause, resume, cancel or retry each one.
- **Presets:** save your format, quality and folder, and reuse them.

**Keep**

- **Catalog:** search everything you have downloaded, open the file or show it in its folder.
- **Finished files:** cover, metadata and subtitles embedded and, if you want, sponsored segments removed with SponsorBlock.

**Forget about the rest**

- **Managed tools:** yt-dlp, FFmpeg and Node.js are installed in your user folder, verified with SHA-256 and updated for you.
- **Your own session:** a companion extension for Brave, Chrome and Edge, Firefox cookies, or accounts kept in the system keychain.
- **Errors you can act on:** ymd explains what failed and offers the next step.
- **Signed automatic updates**, light and dark themes, and an interface in English and Spanish.
- **No analytics or telemetry.**

<table>
  <tr>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshot-catalog-en-dark.webp">
        <img src="docs/assets/screenshot-catalog-en-light.webp" alt="The Catalog, with a search box and the list of downloaded files">
      </picture>
    </td>
    <td width="50%">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/assets/screenshot-addons-en-dark.webp">
        <img src="docs/assets/screenshot-addons-en-light.webp" alt="The Add-ons section, with the Transcriber, the Translator, the Separator and Telegram">
      </picture>
    </td>
  </tr>
  <tr>
    <td align="center">Catalog</td>
    <td align="center">Add-ons</td>
  </tr>
</table>

## Add-ons

Optional features. Install or remove them from the **Add-ons** section. All of them run on your own computer, offline, except Telegram: the links and the files go through its servers.

| Add-on                                                          | What it does                                                                                                  | Source                                                        |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------- |
| [Transcriber](https://ymd.galexbh.dev/en/add-ons/transcriptor/) | Turns what is said in a video or audio file into text and subtitles, in 25 European languages.                | [`ymd-transcribe`](https://github.com/Sakuori/ymd-transcribe) |
| [Translator](https://ymd.galexbh.dev/en/add-ons/traductor/)     | Translates that text and those subtitles between 37 languages.                                                | [`ymd-translate`](https://github.com/Sakuori/ymd-translate)   |
| [Separator](https://ymd.galexbh.dev/en/add-ons/separador/)      | Saves the instrumental, only the voice or a karaoke video.                                                    | [`ymd-separate`](https://github.com/Sakuori/ymd-separate)     |
| [Telegram](https://ymd.galexbh.dev/en/add-ons/telegram/)        | Share a link from your phone and get the file in the chat with your own bot. Also sends files of the Catalog. | Part of ymd                                                   |

## Installation

The [download page](https://ymd.galexbh.dev/en/descargar/) detects your system and offers its newest installer. Every file is also in [Releases](https://github.com/Sakuori/ymd/releases).

| Platform            | File                                     | Notes                                                   |
| ------------------- | ---------------------------------------- | ------------------------------------------------------- |
| Windows 10/11 (x64) | `ymd_<version>_x64-setup.exe`            | Installs for your user, without administrator rights.   |
| macOS 11+           | `ymd_<version>_universal.dmg`            | Apple Silicon and Intel. Not every release includes it. |
| Linux (x64)         | `ymd_<version>_amd64.AppImage` or `.deb` |                                                         |

> [!NOTE]
> The Windows installer is not code signed yet, so SmartScreen may show a warning the first time. Choose **More info → Run anyway**.

The first time you open ymd, the welcome screen installs what is missing. On macOS, FFmpeg comes from Homebrew and ymd shows you the command. See the [installation guide](https://ymd.galexbh.dev/en/guia/instalacion/) for each system, and [Dependencies](https://ymd.galexbh.dev/en/dependencias/) for what is installed and where.

## Cookies and accounts

Some videos need you to be signed in. ymd can use the session of your browser: the cookies go from it to ymd over a local channel, not over the network, and are stored encrypted. See the options and what each one shares in [Cookies and accounts](https://ymd.galexbh.dev/en/cookies/por-que/).

## Development

You need Node 26+, stable Rust and, on Linux, the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
corepack enable
pnpm install
pnpm tauri dev    # the full app
pnpm dev:mock     # only the interface, with a simulated backend
```

| Path              | Contents                                                                                  |
| ----------------- | ----------------------------------------------------------------------------------------- |
| `src/`            | Interface (React 19, TypeScript)                                                          |
| `src-tauri/`      | The app (Rust, Tauri 2): window, tray and commands                                        |
| `src-tauri/core/` | `ymd-core`, what ymd does, without a window: queue, dependencies, authentication, history |
| `extension/`      | ymd Cookies extension (Manifest V3)                                                       |
| `e2e/`            | End-to-end tests                                                                          |

Every change comes with tests. Start with [CONTRIBUTING.md](.github/CONTRIBUTING.md); the [development docs](https://ymd.galexbh.dev/en/desarrollo/contribuir/) cover the architecture, the tests and the releases. The website lives in [`ymd-web`](https://github.com/Sakuori/ymd-web), and the [changelog](CHANGELOG.md) is in Spanish.

## What this project solves

- **A terminal tool turned into an app anyone can use.** People who never open a console paste a link and download; the app installs, verifies and updates its own dependencies.
- **Using the browser's session safely to download what requires an account.** It is the same pattern as fetching your own data from a portal where you have an account.
- **Shipping and updating a desktop app on three operating systems with CI.** Every version is built and published from GitHub Actions, and the app updates itself with signed updates.

The concrete problems along the way, with their cause and fix, are in [Edge cases](https://ymd.galexbh.dev/en/desarrollo/casos-de-borde/).

## License

ymd is released under the [MIT License](LICENSE). The **ymd** name and logo identify the official project and are not covered by it: derived projects must use their own.

The installer does not include yt-dlp or FFmpeg. ymd downloads them from their official sources, and each keeps its own license: see [yt-dlp](https://github.com/yt-dlp/yt-dlp#license) and [FFmpeg](https://ffmpeg.org/legal.html).

ymd is not affiliated with YouTube or any other site. Respect the terms of each site and download only what you have the right to keep.

## Acknowledgements

[yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org/), [Node.js](https://nodejs.org/), [Tauri](https://tauri.app/), [React](https://react.dev/) and [Lucide](https://lucide.dev/).
