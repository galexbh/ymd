---
title: Edge cases
description: Real problems solved while developing ymd, with their cause, their fix and where the code lives.
---

Real failures found while developing ymd, their cause and where the fix lives. Each case follows **Symptom → Cause → Fix → Where it lives**.

## Edge showed as “open” with no windows

- **Symptom:** when reading Edge's cookies, ymd asked to close it even though no window was open.
- **Cause:** Edge's Startup boost keeps the browser running in the background, and the cookie database stays locked meanwhile.
- **Fix:** ymd doesn't read Chromium browsers directly: their cookies come through the extension (**Extension** in **Cookie source**).
- **Where it lives:** `src/screens/settings/AccountsSettings.tsx`.

## yt-dlp can't decrypt Chrome cookies on Windows

- **Symptom:** with Chrome, Brave or Edge on Windows, yt-dlp fails to decrypt the cookies (“Failed to decrypt with DPAPI”).
- **Cause:** Chromium's app-bound encryption only lets the browser itself decrypt its cookies.
- **Fix:** the ymd Cookies extension reads the cookies from inside the browser and hands them to ymd over Native Messaging, with no network. See [Cookie bridge protocol](/ymd/en/desarrollo/puente-de-cookies/).
- **Where it lives:** `src-tauri/src/auth/native_host.rs`, `extension/src/lib/sync.ts`.

## yt-dlp overwrote freshly synced cookies

- **Symptom:** after a download, the cookies the extension had just sent went back to an old version.
- **Cause:** on exit, yt-dlp rewrites the file it got through `--cookies` with what it had in memory when it started.
- **Fix:** each download gets its own copy of the cookie file inside its temporary folder, deleted along with it.
- **Where it lives:** `ephemeral_copy` and `ephemeral_args` in `src-tauri/src/auth/cookies.rs`, used from `src-tauri/src/jobs.rs`.

## Cookies stored in plain text

- **Symptom:** the cookie file arriving through the extension was readable by any program running as the user.
- **Cause:** storing it as-is undid the protection Chromium gives its own cookies.
- **Fix:** the file is sealed with ChaCha20-Poly1305 and a random key kept in the system keychain. Without a keychain (Linux with no Secret Service), it stays an owner-only file and the log says so.
- **Where it lives:** `src-tauri/src/auth/jar.rs`.

## A keychain hiccup left the cookies unencrypted

- **Symptom:** if the keychain failed for a moment (locked, prompt dismissed), the next sync replaced the encrypted file with a plain-text one.
- **Cause:** not being able to read the key was treated the same as having no keychain.
- **Fix:** a file that is already encrypted is never replaced by a plain one: the sync fails, the extension shows the error and the next one tries again. Deleting the cookies in **Settings** starts over.
- **Where it lives:** `write_jar_with` in `src-tauri/src/auth/cookies.rs`.

## ymd deleted other programs' files in the tools folder

- **Symptom:** with a folder already in use (Downloads, for example) as the **Tools folder**, other programs' `.old` and `.part` files disappeared.
- **Cause:** the clean-up of installation leftovers went by extension, without checking whose file it was.
- **Fix:** only the names ymd leaves are deleted: `<tool>.old`, `<tool>.<uuid>.old` and `<tool>.part`.
- **Where it lives:** `leftover_of` in `src-tauri/src/deps/manager.rs`.

## A title could pass itself off as one of ymd's lines

- **Symptom:** none known; found in a security review.
- **Cause:** yt-dlp printed the title as is, and a line break followed by `YMD_FILE|…` read as the path of the final file.
- **Fix:** the title and the path are requested as JSON (`%(title)j`, `%(filepath)j`), which escapes line breaks.
- **Where it lives:** `src-tauri/src/ytdlp/args.rs`, `src-tauri/src/ytdlp/progress.rs`.

## The browser never closed the pipe to ymd

- **Symptom:** after **Download with ymd**, the browser kept waiting for the bridge to close a pipe that never closed.
- **Cause:** on Windows, the ymd launched by the bridge inherited the bridge's standard input and output (the browser's pipes), so the browser never saw them close.
- **Fix:** before launching ymd, the bridge marks those handles as non-inheritable with `SetHandleInformation`.
- **Where it lives:** `src-tauri/src/open_url.rs`.

## The link was lost when the browser opened ymd

- **Symptom:** with ymd closed, **Download with ymd** opened the app but **Receive** stayed empty (in development).
- **Cause:** the link is taken from the backend only once, and in development React StrictMode mounts, unmounts and remounts effects: the first mount took it and lost it on unmount.
- **Fix:** the taken link waits at module level and whichever mount is still alive delivers it, once first-run setup is done.
- **Where it lives:** `src/store/clipboard.ts`.

## The context menu was missing on YouTube's video

- **Symptom:** **Download with ymd** showed on links and on the page, but not when right-clicking YouTube's player.
- **Cause:** Chrome matches `targetUrlPatterns` against the video's `srcUrl`, which on YouTube is a `blob:` URL, so the entry vanished.
- **Fix:** the entry only uses `documentUrlPatterns`, and `clickedLink` picks the right link: the clicked link, the selection or the page, skipping anything that isn't a web link.
- **Where it lives:** `extension/src/lib/sync.ts`, `extension/src/lib/links.ts`.

## Unpacked extensions don't update automatically

- **Symptom:** after updating ymd, the extension loaded in the browser stayed on its previous version.
- **Cause:** an extension loaded unpacked gets no automatic updates; it has to be reloaded by hand.
- **Fix:** the extension sends its version with every sync. When the one bundled with ymd is newer, the extension card asks to open the browser's extensions and click reload on ymd Cookies.
- **Where it lives:** `src/screens/settings/ExtensionCard.tsx`, `extensionOutdated` in `src/screens/settings/extension.ts`.

## YouTube asks to “confirm you're not a bot” in CI

- **Symptom:** the nightly test against real YouTube failed on GitHub runners with nothing changed in ymd.
- **Cause:** YouTube sometimes flags runner IPs and answers “Sign in to confirm you're not a bot”.
- **Fix:** that answer is reported as a warning (`::warning`) and the download checks are skipped; any other failure still breaks the job.
- **Where it lives:** `.github/workflows/nightly-smoke.yml`.

## Resuming downloads without storing secrets

- **Symptom:** quitting ymd mid-download lost those downloads; saving them as-is would have left video passwords or 2FA codes on disk.
- **Cause:** jobs lived only in memory, and their partial files depended on a per-job temporary folder.
- **Fix:** the `pending_jobs` table keeps each unfinished job with its same id, so **Resume** reuses `tmp/<id>` and yt-dlp continues from its `.part` files. Jobs that used a secret only store `needs_secret` and never resume automatically.
- **Where it lives:** `src-tauri/src/jobs.rs`, `src-tauri/src/history.rs`.

## The production minifier rejected a CSS selector

- **Symptom:** the open animation of dropdown lists worked in development, but didn't get through the production CSS minifier.
- **Cause:** the CSS minifier doesn't accept `::picker(select):popover-open`.
- **Fix:** the open state is written with `:open` on the `select` (`.select:open::picker(select)`).
- **Where it lives:** `src/ui/Field.module.css`.

## Changing one window option on one system dropped the rest

- **Symptom:** setting `decorations: false` on Windows alone would leave the window without its title, size and minimum size.
- **Cause:** Tauri merges `tauri.windows.conf.json` into `tauri.conf.json` as a JSON Merge Patch, and a merge patch replaces whole arrays: `app.windows` is one.
- **Fix:** each platform file repeats the full window object, and a test checks that they only differ in what concerns that system.
- **Where:** `src-tauri/tauri.windows.conf.json`, `src-tauri/tauri.macos.conf.json`, `src/app/__tests__/windowConfig.test.ts`.

## Extension screenshots talked to the installed ymd

- **Symptom:** `pnpm ext:shots` left `cookie sync finished` warnings in the log of the ymd on the same machine.
- **Cause:** the extension syncs when installed. With the manifest `key` it keeps its fixed ID, which the installed bridge accepts even from a test Chromium. ymd refused those sends because they were empty.
- **Fix:** the script removes the `key` from its copy: with another ID, the bridge refuses it. Do the same in any script that loads `extension/dist`. The e2e tests register their own fake bridge and restore the previous one when they finish.
- **Where:** `extension/scripts/store-shots.mjs`, `extension/e2e/extension.spec.ts`.
