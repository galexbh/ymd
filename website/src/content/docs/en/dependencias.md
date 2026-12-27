---
title: Dependencies
description: The tools ymd installs, where they're stored and how they're verified.
---

ymd installs the tools it needs in your user folder, checks their SHA-256 checksum when the author publishes one, and keeps them up to date. It installs nothing system-wide. The **Dependencies** screen lists each tool with its level, status (**Installed**, **System**, **Missing**), version and verification.

## Tools

| Tool                                                     | Level       | Purpose                                                                                                     | Source                                                                                                                                                                                                                                                    |
| -------------------------------------------------------- | ----------- | ----------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [yt-dlp](https://github.com/yt-dlp/yt-dlp)               | required    | The download engine.                                                                                        | Official executable from the chosen channel (stable, nightly or master), verified with `SHA2-256SUMS`.                                                                                                                                                    |
| [FFmpeg](https://ffmpeg.org/) (ffmpeg and ffprobe)       | required    | Merges video and audio and converts formats.                                                                | [yt-dlp/FFmpeg-Builds](https://github.com/yt-dlp/FFmpeg-Builds) on Windows and Linux, verified with `checksums.sha256`. On macOS: `brew install ffmpeg`.                                                                                                  |
| [Node.js](https://nodejs.org/)                           | recommended | JavaScript runtime (Node.js) YouTube requires to hand out formats.                                          | The latest LTS release (22 or later) from [nodejs.org](https://nodejs.org/dist/), verified with `SHASUMS256.txt`. Only the `node` executable is kept.                                                                                                     |
| [aria2c](https://aria2.github.io/)                       | optional    | Downloads over several connections at once.                                                                 | Windows: [aria2/aria2](https://github.com/aria2/aria2) (no published checksum). macOS: `brew install aria2`. Linux: `sudo apt install aria2`.                                                                                                             |
| [AtomicParsley](https://github.com/wez/atomicparsley)    | optional    | Embeds cover art in MP4 and M4A files.                                                                      | [wez/atomicparsley](https://github.com/wez/atomicparsley) (no published checksum) on Windows, Apple Silicon macOS and x64 Linux; otherwise Homebrew or apt.                                                                                               |
| [Transcriber](https://github.com/galexbh/ymd-transcribe) | optional    | [Turns speech into text](/ymd/en/guia/transcribir/#on-your-computer-with-the-transcriber) on your computer. | The program, from GitHub, and NVIDIA's [Parakeet Ultra](https://huggingface.co/handy-computer/parakeet-ultra-gguf) model ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)), from Hugging Face. About 710 MiB. x64 Windows, macOS and x64 Linux. |

When there's no downloadable build for your system, the screen shows the package manager command instead.

Actions: **Install everything recommended**, **Check for updates**, and per tool **Install**, **Update** or **Remove**. **Cancel** stops an install under way. If an install fails, the previous copy, if any, is untouched.

## Tools folder

| System  | Default location                                            |
| ------- | ----------------------------------------------------------- |
| Windows | `%LOCALAPPDATA%\ymd\bin`                                    |
| macOS   | `~/Library/Application Support/com.ymd.app/bin`             |
| Linux   | `$XDG_DATA_HOME/com.ymd.app/bin` (usually `~/.local/share`) |

The tools are stored here, outside ymd's installation; removing them doesn't affect your downloads. Change the location in **Settings → Advanced → Tools folder** (**Back to the default** restores it). It has to be a folder on your computer: since ymd runs the programs in it, a network location (`\\server\share`) isn't accepted and the default is used instead; a mapped drive (`Z:\`) does work. **Open data folder** opens the folder where ymd keeps its history, its cookie copy and its [logs](/ymd/en/solucion-de-problemas/#ymds-logs).

## Verification

Every download is checked against the SHA-256 checksum the author publishes before it replaces the installed copy. The **Verification** column reads **SHA-256 verified** or **not verified** (aria2c and AtomicParsley publish no checksums). The swap is atomic: a half-finished update never leaves a broken tool.

The Transcriber is an exception: ymd carries the size and the SHA-256 checksum of its program and its model, so it takes only those files. Its new versions arrive with ymd's. While there are transcriptions under way or queued, it can't be updated or removed.

## System copies

If a tool is already installed on the system (on `PATH`), it shows as **System** and is used. If the system's yt-dlp or Node.js is out of date (for Node.js, older than the latest LTS), ymd can **Install an up-to-date copy**: its own takes precedence and the system file is left untouched.

## JavaScript runtime

YouTube requires running JavaScript to hand out formats. yt-dlp uses the first runtime it finds, in this order:

1. Node.js installed by ymd.
2. Node, Deno, Bun or QuickJS from the system.

ymd only hands yt-dlp runtimes in a version yt-dlp supports (for Node.js, 22 or later). The **JavaScript runtime** section of Dependencies shows which one yt-dlp will use and which others it found. If there's none, install Node.js in one click (**Install Node.js**).

ymd manages Node.js LTS. A Deno installed on the system is still detected and used.
