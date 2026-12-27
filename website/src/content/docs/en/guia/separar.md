---
title: Separate the voice
sidebar:
  label: Separate voice
description: The instrumental, the voice or a karaoke video of what you already downloaded.
---

**Separate voice** splits the sound of a file in your **Catalog** into voice and music. It saves the instrumental, only the voice or a karaoke video, next to the original and without touching it. Everything happens on your computer, offline.

## Before you start: the Separator

The **Separator** is a ymd add-on: an optional program with a model that tells the voice apart. Install it in the **Add-ons** section; it downloads about 55 MiB. Without it, **Separate voice** isn't there.

Removing it deletes the program and its models, not the files you already saved. While separations are running or queued, it can't be updated or removed.

## How to do it

1. In the [**Catalog**](/ymd/en/guia/catalogo/), open the **⋯** menu (**More actions**) of the row and choose **Separate voice**. It isn't there if the file was moved or deleted.
2. Tick **What to save**: one or several.
3. Choose **How to separate** and press **Separate**.

The row shows the percentage and how long is left, and the **X** cancels it without leaving anything behind. If you ask for several, they are done one by one, taking turns with the transcripts and without taking up a download slot. When it finishes, the notice offers **Open** and **Open folder**.

## What is saved

| Option            | What it has                       | File                      |
| ----------------- | --------------------------------- | ------------------------- |
| **Instrumental**  | The music, without the voice      | `Song (instrumental).mp3` |
| **Voice only**    | The voice, without the music      | `Song (vocals).mp3`       |
| **Karaoke video** | The same video, without the voice | `Concert (karaoke).mp4`   |

- **Format:** that of the original if it is MP3, M4A, Opus or FLAC. In any other case, and if the original is a video, the audio comes out as M4A.
- **Cover and tags:** they are kept. The title adds what it is, such as “Song (vocals)”.
- **Karaoke:** only for videos. The picture is copied as it is, without losing quality, with its subtitles and chapters.

The dialog says which ones are **Already saved** and lets you open them. If you ask for one again, ymd asks before it starts whether to **Replace** or **Discard**.

## Fast or Best

|                  | **Fast**                         | **Best**                                         |
| ---------------- | -------------------------------- | ------------------------------------------------ |
| Result           | Some voice may stay in the music | Separates more cleanly                           |
| A 4-minute song  | About 1 minute                   | About 4 minutes, depending on your graphics card |
| It uses          | The processor                    | The graphics card, even an integrated one        |
| It is downloaded | With the Separator               | The first time you choose it: 240 MiB            |

The times are those of the test computer, a laptop with a Ryzen 7 8845HS and its integrated graphics. Yours may take more or less.

**Best** needs a compatible graphics card: with Vulkan on Windows and Linux, or a Mac with Apple Silicon. If ymd finds none, the option is off and the dialog explains why: without one it would take about half an hour per song.

:::tip
With choirs, a lot of echo or a heavily processed voice, more voice stays in the instrumental. That is where **Best** makes the biggest difference.
:::

## Requirements

- **ffmpeg**, which ymd already uses for almost everything. It is in [**Dependencies**](/ymd/en/dependencias/).
- Free space while it works: about 40 MB per minute of audio, plus the size of the video if you ask for the karaoke. It is freed when it ends. ymd checks it before it starts.
- Memory: up to 1 GB with **Fast** and 1.5 GB with **Best**.
- The Separator isn't available on Windows or Linux computers with an ARM processor.

## Where it comes from

The models are by [KUIELab](https://github.com/kuielab/mdx-net-submission) (**Fast**) and by [Kimberley Jensen](https://huggingface.co/KimberleyJSN/melbandroformer) (**Best**), under the MIT license. The program is [ymd-separate](https://github.com/galexbh/ymd-separate), which is open source. ymd carries the size and the SHA-256 checksum of each file, so it only accepts those; new versions arrive with those of ymd.

:::caution
It is for personal use. The rights to the song, and to its instrumental and its voice on their own, still belong to its authors.
:::
