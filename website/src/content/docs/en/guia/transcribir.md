---
title: Transcribe
description: Captions and text for what you already downloaded.
---

**Transcribe** saves what is said in a file of your **Catalog**: captions to watch it with, and a text to read, search or copy. ymd uses the captions the site already has.

## How to do it

1. In the [**Catalog**](/ymd/en/guia/catalogo/), press **Transcribe** in the file's row. It isn't there if the file was moved or deleted.
2. Leave **Spoken language** on **Detect** and press **Transcribe**.

The row shows its progress, and the **X** cancels it. If you ask for several, they are done one by one, without taking up a download slot. When it finishes, ymd tells you and the **Open text** button appears in the row.

## What is saved

The files go next to the original, with its name and the language:

| File   | Saved with      | Good for                                                              |
| ------ | --------------- | --------------------------------------------------------------------- |
| `.srt` | Video           | Watching the video with captions; many players load them on their own |
| `.txt` | Video and audio | Reading, searching or copying                                         |

For example, `Talk.mp4` leaves `Talk.en.srt` and `Talk.en.txt`.

If a file with that name already exists, ymd doesn't touch it: it asks whether to **Replace** or **Discard**.

:::tip
Automatic captions can get names and figures wrong. Check the text before you quote it.
:::

## Which captions are used

First, the ones a person wrote in the spoken language. If there are none, the automatic ones of the original audio. The ones the site translates on its own aren't used, because they don't say what you hear.

Choose the **Spoken language** when the video is dubbed into several languages, or when ymd can't find the captions.

## When it can't be done

You will see [**The site has no captions that can be used**](/ymd/en/solucion-de-problemas/#the-site-has-no-captions-that-can-be-used) in these cases:

- The site has no captions in the spoken language. That is usual outside YouTube, and with music.
- The file is a [section](/ymd/en/guia/descargar/#download-only-a-section).
- The file isn't as long as the site's video, give or take a second. It happens if you removed segments with SponsorBlock: the captions would be out of step.

## Privacy

ymd asks the same site you downloaded from for the captions, with the cookies or the account you have set up. It sends neither your file nor the text anywhere.
