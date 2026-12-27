---
title: Transcribe and translate
sidebar:
  label: Transcribe
description: Captions and text for what you already downloaded, also in another language.
---

**Transcribe** saves what is said in a file of your **Catalog**: captions to watch it with, and a text to read, search or copy. ymd uses the captions the site already has and, if there are none, turns the speech into text on your computer. It can also [translate them](#in-another-language-with-the-translator).

## How to do it

1. In the [**Catalog**](/ymd/en/guia/catalogo/), open the **⋯** menu (**More actions**) of the row and choose **Transcribe**. It isn't there if the file was moved or deleted.
2. Leave **Spoken language** on **Detect** and press **Transcribe**.

The row shows its progress, with a percentage when the text is made on your computer, and the **X** cancels it. If you ask for several, they are done one by one, without taking up a download slot. When it finishes, ymd tells you and the menu of the row gains **Open text**.

## What is saved

The files go next to the original, with its name and the language:

| File   | Saved with      | Good for                                                              |
| ------ | --------------- | --------------------------------------------------------------------- |
| `.srt` | Video           | Watching the video with captions; many players load them on their own |
| `.txt` | Video and audio | Reading, searching or copying                                         |

For example, `Talk.mp4` leaves `Talk.en.srt` and `Talk.en.txt`. If the language isn't known, the name goes without it. A translation is saved separately, with its own: `Talk.es.srt` and `Talk.es.txt`.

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
- **File name:** the Transcriber doesn't say which language it heard. With **Detect**, the files are called `Talk.srt` and `Talk.txt`; if you choose the language, or translate it, they carry `.en`.

It is meant for speech: with music or songs it gets little right.

The model is [Parakeet Ultra](https://huggingface.co/handy-computer/parakeet-ultra-gguf), by NVIDIA, under the [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) license, in the format published by handy-computer. The program is [ymd-transcribe](https://github.com/galexbh/ymd-transcribe), which is open source. ymd carries the size and the SHA-256 checksum of both, so it takes only those files; new versions arrive with ymd's.

The Transcriber isn't available on Windows or Linux computers with an ARM processor. There, only the site's captions are used.

## In another language, with the Translator

When you press **Transcribe**, pick a language in **Translate to**. ymd saves both, the original and the translation, each in its own file. In the player you choose which one to watch, and **Open text** opens the translation.

If the file **already has its text**, the button says **Translate**: ymd translates that text, with any corrections you made, without asking for the captions or listening to the audio again.

**Where the translation comes from:**

1. The site's captions, if a person wrote them in that language.
2. Otherwise, the **Translator**, on your computer. The site's automatic translation isn't used.

If the site only has the captions in the language you ask for, the Transcriber writes the original. Without it, only the translation is saved.

The **Translator** is another add-on. The first time, ymd tells you how much is downloaded and waits for you to press **Install and continue**. The program is under 1 MiB, and each language, 14 to 48 MiB. Between two languages that aren't English it needs two, because the translation goes through it. **Add-ons** shows the ones you have; removing the Translator deletes them all.

- **Languages:** 37, those in the list except Maltese.
- **Language of the text:** you say it, the site says it, or the Translator recognizes it. If it gets it wrong, use **Choose the language**. If the text is already in the language you asked for, ymd saves it and tells you.
- **Time:** it depends on your computer. On the test one, an hour of speech took 10 seconds, and 17 going through English. Listening to the audio, when needed, takes longer than translating it.
- **Automatic captions without punctuation:** a good translation needs to know where each sentence ends. If the site's captions don't say it and you have the Transcriber, ymd listens to the audio instead of using them.
- **If it fails,** the original is saved all the same, and **Retry** only translates.

:::tip
It translates sentence by sentence. It does well with talks and tutorials, and worse with slang, jokes, proper names and songs.
:::

The models are the ones [Mozilla](https://github.com/mozilla/translations) made for Firefox, under the [MPL 2.0](https://www.mozilla.org/MPL/2.0/) license. The program is [ymd-translate](https://github.com/galexbh/ymd-translate), which is open source. As with the Transcriber, ymd only takes the files whose size and SHA-256 checksum it carries, and it isn't available on Windows or Linux with an ARM processor.

## Privacy

ymd asks the same site you downloaded from for the captions, with the cookies or the account you have set up. The Transcriber and the Translator work offline: neither your file nor the text leaves your computer.
