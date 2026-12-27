---
title: Transcribe
description: Captions and text for what you already downloaded.
---

**Transcribe** saves what is said in a file of your **Catalog**: captions to watch it with, and a text to read, search or copy. ymd uses the captions the site already has and, if there are none, turns the speech into text on your computer.

## How to do it

1. In the [**Catalog**](/ymd/en/guia/catalogo/), press **Transcribe** in the file's row. It isn't there if the file was moved or deleted.
2. Leave **Spoken language** on **Detect** and press **Transcribe**.

The row shows its progress, with a percentage when the text is made on your computer, and the **X** cancels it. If you ask for several, they are done one by one, without taking up a download slot. When it finishes, ymd tells you and the **Open text** button appears in the row.

## What is saved

The files go next to the original, with its name and the language:

| File   | Saved with      | Good for                                                              |
| ------ | --------------- | --------------------------------------------------------------------- |
| `.srt` | Video           | Watching the video with captions; many players load them on their own |
| `.txt` | Video and audio | Reading, searching or copying                                         |

For example, `Talk.mp4` leaves `Talk.en.srt` and `Talk.en.txt`. If the language isn't known, the name goes without it.

If a file with that name already exists, ymd doesn't touch it: it asks whether to **Replace** or **Discard**.

:::tip
Automatic text, from the site or from your computer, can get names and figures wrong. Check it before you quote it.
:::

## Which captions are used

First, the ones a person wrote in the spoken language. If there are none, the automatic ones of the original audio. The ones the site translates on its own aren't used, because they don't say what you hear.

Choose the **Spoken language** when the video is dubbed into several languages, or when the text comes out in another one.

The site's captions can't be used in these cases:

- There are none in the spoken language. That is usual outside YouTube, and with music.
- The file is a [section](/ymd/en/guia/descargar/#download-only-a-section).
- The file isn't as long as the site's video, give or take a second. It happens if you removed segments with SponsorBlock: the captions would be out of step.

The text is then made on your computer. You can also ask for that from the start: uncheck **Use the site’s captions if there are any**.

## On your computer, with the Transcriber

The **Transcriber** is a ymd add-on: an optional program, with a model that recognizes speech. The first time it is needed, ymd tells you how much it takes (about 710 MiB) and waits for you to press **Install and continue**. It installs it and goes on with your file. It is also in the **Add-ons** section: open its card to see what it does and how much it takes, install it or remove it. While there are transcriptions under way or queued, it can't be updated or removed.

- **Languages:** it understands 25 European languages: Bulgarian, Croatian, Czech, Danish, Dutch, English, Estonian, Finnish, French, German, Greek, Hungarian, Italian, Latvian, Lithuanian, Maltese, Polish, Portuguese, Romanian, Russian, Slovak, Slovenian, Spanish, Swedish and Ukrainian. With **Detect**, audio in any other language gives a text that makes no sense. In the list, the other languages say **(captions only)**.
- **Time:** it depends on your computer. An hour of audio takes a few minutes, less if there is a graphics card it can use.
- **Resources:** it uses about 1 GB of memory while it works, and gives way to the other programs.
- **File name:** the Transcriber doesn't say which language it heard. With **Detect**, the files are called `Talk.srt` and `Talk.txt`; if you choose the language, they carry `.en`.

It is meant for speech: with music or songs it gets little right.

The model is [Parakeet Ultra](https://huggingface.co/handy-computer/parakeet-ultra-gguf), by NVIDIA, under the [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) license, in the format published by handy-computer. The program is [ymd-transcribe](https://github.com/galexbh/ymd-transcribe), which is open source. ymd carries the size and the SHA-256 checksum of both, so it takes only those files; new versions arrive with ymd's.

The Transcriber isn't available on Windows or Linux computers with an ARM processor. There, only the site's captions are used.

## Privacy

ymd asks the same site you downloaded from for the captions, with the cookies or the account you have set up. The Transcriber works offline: neither your file nor the text leaves your computer.
