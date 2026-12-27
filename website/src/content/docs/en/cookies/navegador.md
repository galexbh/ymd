---
title: Firefox cookies
description: Letting ymd read Firefox's cookies (or Safari's on macOS) directly, and why Chromium browsers go through the extension.
---

With **Cookie source → Firefox**, ymd reads Firefox's cookies on every download. On macOS the option is called **Firefox or Safari** and lets you pick either one.

## Pick a profile

In **Settings → Accounts → Browser cookies**:

1. Choose **Firefox** as the source. ymd detects it (**Detect again** repeats the search). If you don't have it, **Get Firefox** opens its page.
2. Pick the **Profile** if you have several.
3. Click **Test cookies**. If they work, they're used for the next downloads. If it says **YouTube didn't accept your cookies**, ymd could read them, but the session expired or YouTube wants to confirm you're not a bot: open YouTube in that browser, check that you're signed in, then test again.

Firefox can stay open while you download: ymd reads a copy of its cookies.

## Chromium browsers

Brave, Chrome, Edge and other Chromium browsers aren't read directly; they use the [ymd Cookies extension](/ymd/en/cookies/extension/) (source **Extension**). There are two reasons:

- On Windows they encrypt their cookies with app-bound encryption: only the browser itself can decrypt them, so no other program can read them.
- They keep the cookie database locked while they run, and many keep running in the background after the last window closes (Edge's “Startup boost”, for example).

The extension solves both problems: it reads the cookies from inside the browser and works with the browser open, on Windows, macOS and Linux.

More in [Troubleshooting](/ymd/en/solucion-de-problemas/).
