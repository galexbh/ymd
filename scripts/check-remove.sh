#!/usr/bin/env bash
# Removes ymd for real on macOS and Linux, and looks at what is left (docs/specs/desinstalar.md). The
# uninstaller of Windows has its own check: check-uninstall.ps1.
#
#   check-remove.sh <src-tauri/target/.../release>   what was built there: the .deb or the .app
#   check-remove.sh session <command...>             runs it where there is a keychain to write in
#
# Only in a clean computer of GitHub: it deletes the ymd of whoever runs it.
#
# Linux needs: xvfb dbus-daemon gnome-keyring libsecret-tools
set -euo pipefail

if [[ "${GITHUB_ACTIONS:-}" != true || "${RUNNER_ENVIRONMENT:-}" != github-hosted ]]; then
  echo "check-remove: it deletes the ymd of whoever runs it, so it only runs in GitHub" >&2
  exit 1
fi

system=$(uname -s)

# ───────────── A desktop with a keychain ─────────────

# GitHub gives macOS with both. Linux has neither: this starts it all again inside one that ends with
# it, and its keychain is new and open.
if [[ $system == Linux && -z "${YMD_CHECK_SESSION:-}" ]]; then
  # What the services of that desktop say goes to a file: it only matters if something fails.
  said=$(mktemp)
  answer=0
  YMD_CHECK_SESSION=1 xvfb-run -a dbus-run-session -- bash "$0" "$@" 9>&1 >"$said" 2>&1 || answer=$?
  if [[ $answer != 0 ]]; then
    echo "== what the desktop said"
    tail -n 40 "$said"
  fi
  exit "$answer"
fi
if [[ $system == Linux ]]; then
  exec >&9 2>&9 9>&-
  # Its password comes by the standard input. An empty one is as good as any other here.
  echo | gnome-keyring-daemon --unlock --components=secrets >/dev/null
fi
if [[ "${1:-}" == session ]]; then
  shift
  exec "$@"
fi

built=$(cd "${1:?the folder of what was built}" && pwd)

# ───────────── What is different in each system ─────────────

if [[ $system == Darwin ]]; then
  data="$HOME/Library/Application Support/com.ymd.app"
  config=$data
  browser="$HOME/Library/Application Support/Google/Chrome"
  ymd="$built/bundle/macos/ymd.app/Contents/MacOS/ymd"
  window="$HOME/Library/WebKit/com.ymd.app"
  temporary=$(getconf DARWIN_USER_TEMP_DIR)
  # Here the system gives a folder to each program that has a window.
  given=("${temporary}com.ymd.app" "$(getconf DARWIN_USER_CACHE_DIR)com.ymd.app")
  # `-A`: the one that adds it is not the one that deletes it, and nobody is here to answer.
  keep() { security add-generic-password -A -s "$1" -a "$2" -w secret; }
  has() { security find-generic-password -s "$1" -a "$2" >/dev/null 2>&1; }
else
  data="${XDG_DATA_HOME:-$HOME/.local/share}/com.ymd.app"
  config="${XDG_CONFIG_HOME:-$HOME/.config}/com.ymd.app"
  browser="${XDG_CONFIG_HOME:-$HOME/.config}/google-chrome"
  ymd=/usr/bin/ymd
  window="$data/localstorage"
  temporary=/tmp
  given=()
  keep() { echo -n secret | secret-tool store --label "keyring:$2@$1" service "$1" username "$2"; }
  has() { secret-tool lookup service "$1" username "$2" >/dev/null; }
fi
bridge="$browser/NativeMessagingHosts/com.ymd.cookies.json"

# ───────────── Checks ─────────────

failed=0
check() {
  local what=$1
  shift
  if "$@"; then
    echo "  ok    $what"
  else
    echo "  FAIL  $what"
    failed=1
  fi
}
is() { [[ "$1" == "$2" ]]; }
there() { [[ -e "$1" || -L "$1" ]]; }
gone() { ! there "$1"; }
none_given() {
  local path
  for path in ${given[@]+"${given[@]}"}; do
    gone "$path" || return 1
  done
}
lacks() { ! has "$1" "$2"; }

# What has the name of ymd in the home. Not where it was built, nor what is as large as a system.
named_ymd() {
  find "$HOME" \( -path "${GITHUB_WORKSPACE:-$PWD}" -o -path "$HOME/work" \
    -o -path "$HOME/Library/Android" -o -path "$HOME/Library/Developer" -o -name pnpm \
    -o -name .cargo -o -name .rustup -o -name node_modules \) -prune \
    -o -iname '*ymd*' -print -prune 2>/dev/null | sort || true
}
new_ones() { comm -13 <(echo "$before") <(named_ymd); }
nothing_new() {
  local new
  new=$(new_ones)
  [[ -z "$new" ]] || {
    sed 's/^/        /' <<<"$new"
    return 1
  }
}

# Runs the removal, which has to answer with that code.
remove() {
  local code=$1 answer=0
  shift
  "$ymd" --remove-everything "$@" || answer=$?
  check "it answers $code" is "$answer" "$code"
}

# The names that ymd gives to the key of the cookies, an account and its bot.
keys=(cookie-jar-key twitch.tv "telegram bot")
# One thing of each kind, as ymd would have them.
fill() {
  mkdir -p "$data/bin/ymd-translate-models-1/es-en" "$data/karaoke/1" "$data/characters/a" "$config"
  echo x >"$data/bin/yt-dlp"
  echo x >"$data/bin/ymd-translate-models-1/es-en/model.bin"
  echo x >"$data/karaoke/1/voice.wav"
  echo x >"$data/characters/a/character.json"
  [[ -e "$config/settings.json" ]] || echo '{}' >"$config/settings.json"
  local key
  for key in "${keys[@]}"; do
    has ymd "$key" || keep ymd "$key"
  done
}

# ───────────── With ymd open ─────────────

echo "== what has its name before"
before=$(named_ymd)
echo "${before:-  nothing}"
# ymd only tells the browsers that are there about itself.
mkdir -p "$browser"
# Of a program with almost the same name.
has ymd-other twitch.tv || keep ymd-other twitch.tv
if [[ $system == Linux ]]; then
  sudo apt-get install -y -qq "$built"/bundle/deb/*.deb >/dev/null
fi

touch "$temporary/before-ymd"
"$ymd" >"$temporary/ymd-said" 2>&1 &
opened=$!
trap 'kill "$opened" 2>/dev/null || true' EXIT
for _ in {1..60}; do
  there "$window" && there "$bridge" && break
  sleep 0.5
done
# The window goes on writing for a moment.
sleep 6
echo "== open"
check "ymd is open" kill -0 "$opened"
check "the browser knows ymd" there "$bridge"
fill
remove 2
for path in "$data/bin/yt-dlp" "$data/karaoke" "$config/settings.json" "$data/auth" "$bridge"; do
  check "it stays: ${path#"$HOME/"}" there "$path"
done
check "its keys stay" has ymd twitch.tv
check "ymd is still open" kill -0 "$opened"

kill "$opened"
wait "$opened" 2>/dev/null || true
trap - EXIT

echo "== what ymd and its window leave"
while IFS= read -r path; do
  echo "  ${path#"$HOME/"}"
  if [[ -d "$path" ]]; then
    (cd "$path" && find . -mindepth 1 -maxdepth 1 | sort | sed 's/^\.\//    /')
  fi
done <<<"$(new_ones)"
echo "== what else is new, for whoever reads this"
places=("$temporary")
if [[ $system == Darwin ]]; then
  places+=("$(getconf DARWIN_USER_CACHE_DIR)")
fi
{
  cd "$HOME"
  find . \( -path "${GITHUB_WORKSPACE:-$PWD}" -o -path ./work -o -iname '*ymd*' \
    -o -name mesa_shader_cache \) -prune \
    -o -newer "$temporary/before-ymd" -type f -print 2>/dev/null | cut -d/ -f2-4 | sort -u
  find "${places[@]}" -mindepth 1 -maxdepth 1 -newer "$temporary/before-ymd" 2>/dev/null
  cd "$OLDPWD"
} | sed 's/^/  /' || true

# ───────────── With ymd closed ─────────────

echo "== marked"
SECONDS=0
remove 0
echo "  it took $SECONDS s"
check "nothing of ymd is left" nothing_new
check "nor in what the system gave it" none_given
for key in "${keys[@]}"; do
  check "its key went: $key" lacks ymd "$key"
done
check "another program keeps its key" has ymd-other twitch.tv

echo "== again"
remove 0
check "nothing of ymd is there" nothing_new

echo "== downloads_stay"
fill
mkdir -p "$data/Videos"
echo x >"$data/Videos/holidays.mp4"
remove 7
check "only the download is there" \
  is "$(find "$data" -type f)" "$data/Videos/holidays.mp4"
check "its keys are not there" lacks ymd twitch.tv
rm -r "$data"

echo "== keep_keys"
fill
if [[ $system == Linux ]]; then
  # A system without a keychain.
  DBUS_SESSION_BUS_ADDRESS=unix:path=/nowhere remove 3
  check "without the keys, the data stays" there "$data/karaoke"
  check "the keys stay" has ymd cookie-jar-key
fi
remove 6 --keep-keys
check "nothing else is left" nothing_new
check "the keys stay" has ymd cookie-jar-key
remove 0
check "and then they go" lacks ymd cookie-jar-key

if [[ $system == Linux ]]; then
  echo "== the program, as the window says"
  sudo apt-get remove -y -qq ymd >/dev/null
  check "it goes" gone "$ymd"
fi

echo "== at the end"
# The system can write again what it remembered of ymd.
sleep 3
check "nothing of ymd came back" nothing_new
check "nor what the system gave it" none_given
exit "$failed"
