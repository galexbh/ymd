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
- **Where it lives:** `ephemeral_copy` and `ephemeral_args` in `src-tauri/src/auth/cookies.rs`, used from `src-tauri/src/jobs/run.rs`.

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

## A failed update could leave ymd without the tool

- **Symptom:** none known; found in a code review.
- **Cause:** to replace a tool, the previous one is renamed to `.old`. If both the replacement and the way back failed, nothing said so, and the next start deleted the `.old`, which was the only copy.
- **Fix:** the error says where the copy is. On start, if the manifest still lists the tool and its file is gone, the newest `.old` is put back.
- **Where it lives:** `restore` and `restore_replaced` in `src-tauri/src/deps/manager.rs`.

## Saving an account could drop the others from the list

- **Symptom:** none known; found in a code review.
- **Cause:** when `accounts.json` could not be read, it was taken as empty and written over. The passwords of the other accounts stayed in the keychain, but ymd no longer saw them.
- **Fix:** the list is read before the keychain is touched. If it can't be read, the whole change fails; if it is damaged, it is set aside as `accounts.json.bak-<date>` and a new one starts.
- **Where it lives:** `index_to_change` and `OsKeychain::change` in `src-tauri/src/auth/keychain.rs`.

## ymd could fail to open without saying why

- **Symptom:** none known; found in a code review.
- **Cause:** an error in `setup` ends Tauri with a panic, and the released build has no console. A **Tools folder** on a drive that is not connected, or a damaged Catalog, was enough. Besides, settings that could not be read were taken as empty and saved over.
- **Fix:** without the folder, the tools show as not installed and ymd opens. A damaged Catalog or settings file is set aside as `history.sqlite3.bak-<date>` or `settings.json.bak-<date>`. Whatever still stops ymd from starting is explained in a dialog.
- **Where:** `start` and `tell_and_quit` in `src-tauri/src/lib.rs`, `open_or_begin_again` in `history.rs`, `set_aside` in `paths.rs`.

## A finished download could stay in progress

- **Symptom:** yt-dlp had already exited, but the download did not end until it was canceled.
- **Cause:** ymd waited for yt-dlp's output to close, and a process yt-dlp had started (FFmpeg, aria2c) could outlive it and keep it open.
- **Fix:** once yt-dlp exits, ymd waits for the rest of the output for `PIPE_GRACE` (5 s) at most, as it does when checking a link or testing the cookies.
- **Where it lives:** `execute` in `src-tauri/src/jobs/run.rs`; the fake yt-dlp's `orphan` scenario.

## A locked keychain could hold downloads back

- **Symptom:** none known; found in a code review.
- **Cause:** the keychain, SQLite and the disk were used inside `async` tasks. When the system asked to unlock the keychain, the wait held one of the threads that move downloads along.
- **Fix:** that work goes to `spawn_blocking` through the `blocking` function (one for the commands, one for the queue). Use it in any new command that touches the keychain, the database or the disk.
- **Where it lives:** `src-tauri/src/commands/mod.rs`, `src-tauri/src/jobs.rs`.

## A title could pass itself off as one of ymd's lines

- **Symptom:** none known; found in a security review.
- **Cause:** yt-dlp printed the title as is, and a line break followed by `YMD_FILE|…` read as the path of the final file.
- **Fix:** the title and the file's details are requested as JSON (`%(title)j`, `%(.{filepath,id,…})j`), which escapes line breaks.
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

## A site's limit looked like an unknown failure

- **Symptom:** YouTube limited the connection (HTTP 429), and checking a link said “The download failed for an unexpected reason”, with **Retry** in plain sight.
- **Cause:** yt-dlp only mentioned the 429 in a warning, and its error was “No player URL available”. ymd checked links with `--no-warnings`, so the warning never reached it.
- **Fix:** checking a link and testing the cookies let warnings through. The `rate_limited` code recognizes the 429 and YouTube's hourly limit, which starts with “Video unavailable”. When the `ERROR` line says something more precise, it wins.
- **Where it lives:** `src-tauri/src/ytdlp/errors.rs`, `probe_args` in `src-tauri/src/ytdlp/args.rs`, `test_argv` in `src-tauri/src/auth/cookies.rs`.

## The cookie test passed what YouTube turned down

- **Symptom:** **Test cookies** said “The cookies work” even though YouTube asked to confirm you're not a bot, limited the connection or had closed the session.
- **Cause:** the test uses `--ignore-no-formats-error` so the cookies don't take the blame when Node.js is missing. With that option yt-dlp turns the refusal into a warning and exits 0; an expired session is never more than a warning, because the test video is public. ymd only looked at the exit code.
- **Fix:** when yt-dlp exits 0, `refusal` reads its warnings. It is a refusal when the session expired, or when no format is left and a warning says why. A lone 429 doesn't count if the video can be played.
- **Where it lives:** `test_url` and `refusal` in `src-tauri/src/auth/cookies.rs`; samples in `src-tauri/tests/fixtures/stderr/cookie_test/`.

## The captions of a video could be a translation

- **Symptom:** none; it was avoided while designing **Transcribe**.
- **Cause:** YouTube offers over a hundred languages in `automatic_captions`, and nearly all are machine translations of the others. Asking for `es` in an English video returns text nobody said. A dubbed video also has one original track for each dub.
- **Fix:** only the `subtitles` tracks in the spoken language and the automatic ones that end in `-orig` count. With several `-orig` and no known language, ymd asks to choose it.
- **Where it lives:** `choose` in `src-tauri/src/transcribe/captions.rs`.

## The data of a video could carry the cookies to disk

- **Symptom:** none; it was avoided while designing **Transcribe**.
- **Cause:** yt-dlp can start from the data of an earlier query (`--load-info-json`), so the site isn't asked twice. But `-J` output includes the session's cookies and the headers of each format, in plain text.
- **Fix:** the whole answer stays in memory. The temporary `info.json` only has the chosen track, without `cookies` or session headers, and is deleted at the end.
- **Where it lives:** `only` and `anonymous` in `src-tauri/src/transcribe/captions.rs`.

## The graphics card can fail halfway through a transcript

- **Symptom:** none; it was avoided when the **Transcriber** was designed.
- **Cause:** a graphics driver can fail, run out of memory, hang or end the program without a word. With the same file, the processor does finish.
- **Fix:** if the program says that the graphics card failed, or dies or hangs while using it, ymd drops what it got and tries once more with `--backend cpu`. It counts as hung after 2 minutes without loading the model or 5 without getting further; the time the computer sleeps doesn't count. It doesn't repeat it if it was already on the processor or if you canceled it.
- **Where:** `transcribe` and `attempt` in `src-tauri/src/transcribe/engine.rs`, and `Patience` in `src-tauri/src/addon/program.rs`.

## The captions came before the voice

- **Symptom:** in a video whose audio starts 2.7 s after the picture, the `.srt` was 2.7 s early. A review found it before it was published.
- **Cause:** the Transcriber gets samples without times, and FFmpeg doesn't put silence where the file has no audio, neither at the start nor in a gap.
- **Fix:** the filter `aresample=async=1:first_pts=0` fills those holes.
- **Where:** `samples` in `src-tauri/src/addon/media.rs`. The test `real_ffmpeg_keeps_the_times` uses the real FFmpeg and is run by hand.

## Cancel didn't stop an install when the folder changed

- **Symptom:** after changing the tools folder while one was being installed, **Cancel** did nothing and the download went on into the former folder. A review found it.
- **Cause:** each folder has its own `DepsManager`, and the cancel went to the new one.
- **Fix:** changing the folder cancels what was being installed in the former one, and the report always comes from the current one.
- **Where:** `settings_set` in `src-tauri/src/commands/settings.rs` and `announce` in `src-tauri/src/commands/deps.rs`.

## The file name didn't carry the language

- **Symptom:** `Talk.srt` instead of `Talk.en.srt` when transcribing on the computer with **Detect**.
- **Cause:** the model understands 25 languages, but doesn't say which one it heard. Asking another speech model gets it right less than nine times out of ten.
- **Fix:** ymd doesn't guess. The language is only written if the site says it, you choose it, or the Translator recognizes it, since it sees it in the text.
- **Where:** `speaks` in `src-tauri/src/deps/transcriber.rs` and `listen` in `src-tauri/src/transcribe/mod.rs`.

## Translating captions one by one broke the sentences

- **Symptom:** none; it was avoided when the **Translator** was designed.
- **Cause:** a caption is usually half a sentence. Translated on its own it loses its meaning, and the order of words changes from one language to another. YouTube's automatic ones also come, at times, without periods or capitals.
- **Fix:** they are joined until the sentence is complete, it is translated whole, and it is spread over the same stretch. If the text has no punctuation and the Transcriber is installed, ymd listens to the audio, because the Transcriber does write it.
- **Where:** `src-tauri/src/transcribe/sentences.rs` and `hears_better` in `src-tauri/src/transcribe/mod.rs`.

## A translation passed for the original

- **Symptom:** with a video that was already translated, asking for its own language offered to replace the original with the translation of its translation. And after transcribing it again, the next translation came from another translation. The real test and a review found it before it was published.
- **Cause:** the catalog remembered the last text, and ymd worked out the original from the dates of the files. Replacing one gives it a new date.
- **Fix:** the catalog remembers the original, and a translation doesn't change it. The date only decides what **Open text** opens.
- **Where:** `earlier` and `last` in `src-tauri/src/transcribe/files.rs`, and `text` of `Ready` in `src-tauri/src/transcribe/mod.rs`.

## TikTok mixes machine translations with the captions

- **Symptom:** none; a review found it.
- **Cause:** yt-dlp puts all of them in `subtitles`, where other sites only have the ones a person wrote, and doesn't say which ones they are.
- **Fix:** on TikTok and Douyin they aren't used as a translation. The Translator does it.
- **Where:** `mixes_machines` in `src-tauri/src/transcribe/captions.rs`.

## Replacing both languages at once failed

- **Symptom:** pressing **Replace** with the original and the translation gave `The file exists`. A test found it before it was published.
- **Cause:** each file is first written under a temporary name, which only carried the extension. With two languages there are two `.srt` files.
- **Fix:** the temporary name carries the number of the file.
- **Where:** `replace` in `src-tauri/src/addon/files.rs`.

## Closing the Separator left the graphics card working

- **Symptom:** if something killed `ymd-separate`, its graphics engine went on alone for minutes, with the temporary folder open. A review found it before it was published.
- **Cause:** **Best** uses a second program, a child of the first, and a child isn't told when its parent dies.
- **Fix:** the engine listens to a pipe that only the parent keeps open; when it closes, it ends. On cancel, ymd also closes the process tree.
- **Where:** `engine/leash.cpp` in [ymd-separate](https://github.com/galexbh/ymd-separate) and `run` in `src-tauri/src/addon/program.rs`.

## The cover was lost in Opus and doubled in MKV

- **Symptom:** none in a published version. Opus was avoided while designing the **Separator**; a review found MKV.
- **Cause:** each format carries it in its own way. Ogg, inside a tag that FFmpeg doesn't write. Matroska, as an attached file, and when FFmpeg copies it, it becomes a second video track.
- **Fix:** ymd takes the image out. For Opus it builds the `METADATA_BLOCK_PICTURE` tag and hands it to FFmpeg in a file, because it wouldn't fit in the arguments. For MKV it attaches it again with `-attach`.
- **Where:** `picture`, `block` and `karaoke` in `src-tauri/src/separate/media.rs`. The test `real_ffmpeg_keeps_everything_but_the_sound` uses the real FFmpeg and is run by hand.

## A question at the end could cost half an hour

- **Symptom:** none; it was avoided while designing **Separate voice**.
- **Cause:** Transcribe asks about the files that already exist once it has the result. Separating takes minutes, and discarding it then would throw that work away.
- **Fix:** the names are known before it starts, so it asks before. If a file appears meanwhile, it asks again at the end: it never replaces without that click.
- **Where:** `Separations::run` and `resolve` in `src-tauri/src/separate/mod.rs`.

## Replace also covered files the question didn't name

- **Symptom:** ymd asked about one file and, if another appeared before saving, it replaced both. A review found it. In **Transcribe** it was there since 0.13.0, while the question was still waiting for an answer.
- **Cause:** the answer was kept as a yes for the whole run.
- **Fix:** the yes keeps the names in the question. If there is another file in the way when saving, none is touched and it asks again. And a separation canceled at the last moment replaces nothing either.
- **Where:** `put` in `src-tauri/src/addon/files.rs`.

## Two videos with the same title ended up as one

- **Symptom:** none; it was avoided when the identifier left the default name.
- **Cause:** without `%(id)s` in the template, yt-dlp sees the first video's file and takes the second as downloaded, with no error. At the same time, both write to the same place.
- **Fix:** yt-dlp always works with ` [%(id)s]` in the name. At the end, ymd takes it off only if the clean name is free; otherwise the file keeps the identifier. The name is reserved by creating it exclusively, so two downloads can't take the same one.
- **Where it lives:** `marks_id` in `src-tauri/src/ytdlp/args.rs`, `settle_name` in `src-tauri/src/jobs/run.rs` and `src-tauri/src/jobs/names.rs`.

## Resuming downloads without storing secrets

- **Symptom:** quitting ymd mid-download lost those downloads; saving them as-is would have left video passwords or 2FA codes on disk.
- **Cause:** jobs lived only in memory, and their partial files depended on a per-job temporary folder.
- **Fix:** the `pending_jobs` table keeps each unfinished job with its same id, so **Resume** reuses `tmp/<id>` and yt-dlp continues from its `.part` files. Jobs that used a secret only store `needs_secret` and never resume automatically.
- **Where it lives:** `src-tauri/src/jobs.rs`, `src-tauri/src/history.rs`.

## Resuming could take a half-made file for a finished one

- **Symptom:** after stopping yt-dlp at a bad moment and resuming, the download ended as **Archived** with a song cut short or a damaged video. Verified with yt-dlp 2026.12.22.
- **Cause:** yt-dlp takes any file that already has the final name for a finished one, and it leaves three kinds half made:
  - **Converted audio:** FFmpeg writes straight to `X.mp3`, and its source `X.webm` is only deleted at the end.
  - **Copy between drives:** when the output folder is on another drive, moving means copying. On Windows a half-made copy already has the full size, with zeros in what is missing, so comparing sizes doesn't catch it.
  - **aria2c's `.part`:** it fills up in several places at once. If yt-dlp's own downloader takes over, it continues from the end and leaves the holes.
- **Fix:** before starting yt-dlp again, `prepare` deletes audio that still has its source beside it, the half-made copy, and the `.part` with its `.aria2` when aria2c is no longer used. A copy only counts as half made if every byte equals the original's or is zero: a different file is never touched. The half-made copy is also deleted when canceling and when the download fails.
- **What needs nothing:** when merging video and audio, FFmpeg writes to a temporary file, and a cut thumbnail is downloaded again.
- **Where it lives:** `src-tauri/src/jobs/tmp.rs`.

## A resumed playlist went through what it already had

- **Symptom:** when resuming a playlist, yt-dlp extracted and tagged every saved item again.
- **Cause:** without **Skip what's already downloaded**, yt-dlp doesn't know which items it finished.
- **Fix:** ymd notes each item in `tmp/<id>/saved.txt` after recording it in the Catalog, and on resume it hands over a copy (`skip.txt`) as `--download-archive`. It is a copy because yt-dlp adds lines before ymd records the file: if it stopped right then, the item would be missing from the Catalog. For the same reason, stopping a download reads the `YMD_FILE` lines yt-dlp had already printed.
- **Where it lives:** `note_saved` in `src-tauri/src/jobs/tmp.rs`, `save_last_files` in `src-tauri/src/jobs/run.rs`.

## A paused download isn't a finished one

- **Symptom:** none; avoided while designing the pause.
- **Cause:** `RunGuard` failed any download whose run ended without a final status, and that is how a pause ends. Looking at the status doesn't help either: by the time the guard goes, the download may be resumed and running.
- **Fix:** each run notes in `settled` that it closed its download properly. Pausing and canceling are decided under the same lock (`park`), and canceling wins.
- **Where it lives:** `src-tauri/src/jobs/run.rs`.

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
