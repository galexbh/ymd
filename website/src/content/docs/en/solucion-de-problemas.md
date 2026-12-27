---
title: Troubleshooting
description: What each error ymd shows means and how to fix it.
---

When a download fails, ymd turns the yt-dlp error into a message with its fix and a button that takes you there. Each entry on this page uses the title the app shows, followed by the error's internal code (useful when reporting a problem). **Show the error detail** expands yt-dlp's last line.

## Session and access

### YouTube wants to confirm you're not a bot

`bot_check`. YouTube blocked the request until you prove you're a person, which needs a signed-in session.

**Fix:** turn on your browser cookies in **Settings → Accounts**, then try again. The **Open Settings → Accounts** button takes you there. With Brave, Chrome, Edge or another Chromium browser, use the [ymd Cookies extension](/ymd/en/cookies/extension/) on any system; with Firefox (or Safari on macOS), ymd [reads the cookies directly](/ymd/en/cookies/navegador/).

If they're already on, click **Test cookies** on that same screen: it tells you whether YouTube accepts them.

### Age-restricted video

`age_restricted`. The video is only shown to accounts that confirmed they're adults.

**Fix:** sign in to an adult account in your browser and turn on its cookies in **Settings → Accounts**.

### This content requires signing in

`login_required`. The site requires a session for this content.

**Fix:** turn on your browser cookies or add your site account in **Settings → Accounts** (see [Site accounts](/ymd/en/cookies/cuentas/)).

### The video is private

`private`. The uploader marked it private.

**Fix:** if your account has access, turn on your browser cookies in **Settings → Accounts** and retry.

### The video is no longer available

`unavailable`. The site says the video doesn't exist or can't be watched.

**Fix:** it may have been removed or blocked. Open the link in your browser to confirm.

### Not available in your country

`geoblocked`. The uploader restricted the video by region.

**Fix:** download from a connection located in an allowed region.

## Browser cookies

### The browser is locking its cookies

`cookies_locked`. The browser is open and keeps its cookie database locked, so yt-dlp can't read it.

**Fix:** it happens with Chromium browsers, which ymd doesn't read directly. Choose **Extension** as the source in **Settings → Accounts** and use the [ymd Cookies extension](/ymd/en/cookies/extension/), which works with the browser open.

### Couldn't read the browser's cookies

`cookies_decrypt`. yt-dlp found the cookies but couldn't decrypt them. On Windows, Brave, Chrome and Edge encrypt them so no other program can read them (see [Chromium browsers](/ymd/en/cookies/navegador/#chromium-browsers)).

**Fix:** choose **Extension** as the source in **Settings → Accounts** and use the [ymd Cookies extension](/ymd/en/cookies/extension/). As an alternative, use [Firefox cookies](/ymd/en/cookies/navegador/).

## Tools

### ffmpeg is missing

`ffmpeg_missing`. yt-dlp needs ffmpeg to join video and audio or to convert the format.

**Fix:** install it with one click in **Dependencies** (the **Install ffmpeg** button). On macOS, install it with `brew install ffmpeg`.

### The JavaScript runtime (Node.js) is missing

`js_runtime_missing`. YouTube requires running JavaScript to list formats, and there's no supported runtime.

**Fix:** install Node.js in **Dependencies** (the **Install Node.js** button). See [JavaScript runtime](/ymd/en/dependencias/#javascript-runtime).

### A required tool is missing

`binary_missing`. yt-dlp or another required tool can't be found.

**Fix:** open **Dependencies** and install whatever is marked as missing (the **Install what's missing** button).

## Link and network

### This link isn't supported

`unsupported_url`. yt-dlp doesn't recognize the address.

**Fix:** check that it points to a video or a playlist. If the site is new, update yt-dlp in **Dependencies** (the **Check yt-dlp in Dependencies** button). See also [Supported sites](/ymd/en/cookies/cuentas/#supported-sites).

### The connection dropped

`network`. The connection dropped or the server didn't answer.

**Fix:** check your internet connection and try again. If you use a proxy in [**Settings → Network**](/ymd/en/guia/red/), check that it is running and that the address is right; a proxy that doesn't answer causes this same error.

### The site limited your connection

`rate_limited`. The site got too many requests from your network and stopped answering for a while (error 429). Traffic from other devices that share your address can also cause it.

**Fix:** the **Open in the browser** button opens the link; if the site asks for a captcha, solve it. Then wait before you press **Retry**: every attempt can make the limit last longer, and there is no fixed time for it to end. If you can't wait, use another connection. Updating yt-dlp doesn't lift it.

## Disk and folders

### The disk is full

`disk_full`. The destination folder's disk is full.

**Fix:** free up space or choose another destination folder in **Settings → Downloads** (the **Change folder in Settings** button).

### No permission to write to the folder

`permission_denied`. Your user can't write to the destination folder.

**Fix:** choose another destination folder in **Settings → Downloads**.

## Transcripts and separations

### The site has no captions that can be used

`no_captions`. ymd found no captions in the spoken language, or the ones there are don't fit your file because it is a section or isn't as long as the original.

**Fix:** if the video is dubbed, or if you know which language they speak, use **Choose the language**. You will only see this notice where the [Transcriber](/ymd/en/guia/transcribir/#on-your-computer-with-the-transcriber) isn't available; on the other systems, it makes the text.

### The Transcriber is missing

`transcriber_missing`. The site has no captions that can be used, or you asked not to use them, and the program that turns speech into text is missing.

**Fix:** press **Install and continue**. ymd downloads it only once, about 710 MiB, and goes on with your file.

### The Transcriber doesn't understand that language

`language_unsupported`. You chose a language the [model doesn't cover](/ymd/en/guia/transcribir/#on-your-computer-with-the-transcriber), or it is the one the site says is spoken.

**Fix:** if the file is in another language, use **Choose the language**.

### No speech was found in the file

`no_speech`. The Transcriber went through all the audio and heard no words. That is normal in instrumental music or in a video without sound. Nothing was saved.

### The file changed or is gone

`file_changed`. The file or its catalog entry changed while ymd was working on it. Nothing was saved.

**Fix:** check that the file is still in its folder and try again.

### The file's folder can't be written to

`folder_not_writable`. The result is saved next to the file, and your user can't write there.

**Fix:** the **Open folder** button takes you to it. Check that it isn't read-only and press **Retry**.

### Couldn't transcribe the file

`transcribe_failed`. Something failed while asking for the captions, making the text or saving it, for a reason ymd doesn't recognize.

**Fix:** press **Retry**. If it fails again, update yt-dlp in **Dependencies** and copy the technical detail if you need to report it.

If it failed on your computer, the fix is in the Transcriber: remove it in **Add-ons** and install it again. If there is little free memory, close other programs before you retry. On Windows, **Smart App Control** can block it, because the program isn't signed.

### The Translator is missing

`translator_missing`. The program that translates, or the language you asked for, is missing. The original text is already saved.

**Fix:** press **Install and continue**. ymd downloads only what is missing and goes on with the [translation](/ymd/en/guia/transcribir/#in-another-language-with-the-translator).

### The text is already in that language

`same_language`. There was nothing to translate, and the text is saved.

**Fix:** if it is really in another language, use **Choose the language**.

### Couldn't translate the text

`translate_failed`. The Translator didn't recognize the language of the text, has none for it, or failed. The original is saved.

**Fix:** press **Retry** or use **Choose the language**. If it fails again, remove the Translator in **Add-ons** and install it again. On Windows, **Smart App Control** can block it, because the program isn't signed.

### The Separator is missing

`separator_missing`. The program that separates the voice, or the model for **Best**, is missing.

**Fix:** press **Install and continue**. ymd downloads only what is missing and goes on with the [separation](/ymd/en/guia/separar/).

### The file has no sound

`no_audio`. There is nothing to separate. It happens with videos downloaded without audio.

### Couldn't separate the voice

`separate_failed`. The Separator failed, ran out of memory or the graphics card stopped answering. Nothing was saved.

**Fix:** press **Retry**. If you were using **Best**, **Use Fast** doesn't need the graphics card; updating its driver can fix it too. If there is little free memory, close other programs. If it fails again, remove the Separator in **Add-ons** and install it again. On Windows, **Smart App Control** can block it, because the program isn't signed.

## Other

### The download failed for an unexpected reason

`unknown`. yt-dlp failed with an error ymd doesn't recognize.

**Fix:** try again. If it fails again, update yt-dlp in **Dependencies** and copy the technical detail if you need to report it. Sites change often; the [Nightly](/ymd/en/guia/actualizaciones/#update-channel) channel usually gets the fix first.

### Windows protected your PC (SmartScreen)

When installing ymd on Windows, SmartScreen may show this warning because the installer isn't code-signed (Authenticode).

**Fix:** select **More info**, then **Run anyway**. See [Installation](/ymd/en/guia/instalacion/#smartscreen-warning).

## Reporting a problem

### ymd's logs

ymd notes what it does (how long each stage of a download takes, how it ended, the error code, tool updates and how many cookies came in from the extension) in text files inside its data folder, under `logs`:

- **Windows:** `%APPDATA%\com.ymd.app\logs`
- **macOS:** `~/Library/Application Support/com.ymd.app/logs`
- **Linux:** `~/.local/share/com.ymd.app/logs`

**Settings → Advanced → Open data folder** opens that folder. There's one file per day (`ymd.YYYY-MM-DD.jsonl`), and ymd automatically deletes the ones older than 14 days (and the oldest ones if together they exceed 20 MB).

The logs never leave your computer: ymd has no analytics or telemetry and sends them nowhere. They don't store links, passwords, 2FA codes or cookies either; before writing each line, ymd strips web addresses, the video id, server and file that yt-dlp quotes in its errors, your home-folder paths and anything that looks like a token. Only the addresses ymd downloads its own tools from remain.

### Export diagnostics

To report a problem in [ymd's issues](https://github.com/galexbh/ymd/issues):

1. Open **Settings → Advanced** and click **Export diagnostics**.
2. Choose where to save the `ymd-diagnostico-YYYYMMDD-HHMM.zip` file. When it's done, the **Diagnostics saved** notice has **Show in folder**.
3. Attach that zip to the issue and describe what you did and what you expected.

The zip is created on your computer and is only shared if you attach it. It contains:

- `info.txt`: ymd's version, operating system and architecture, language, the yt-dlp, FFmpeg and Node.js versions, the JavaScript runtime in use and a summary of your settings (only options and numbers, like the yt-dlp channel or how many simultaneous downloads; no folders).
- `logs/`: the logs from the last 14 days, cleaned again on export.
- `timings.txt`: how long each stage (download, merge, post-processing) of the latest downloads took.

It doesn't contain your history, the download archive, cookies, passwords, system keychain data or your settings file.
