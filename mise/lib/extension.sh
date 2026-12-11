# Helpers for the tasks of the GNOME Shell extension. Source it after common.sh.

EXT_DIR="$ROOT/extension"
# The headless session the extension is tried in: two monitors of different sizes.
EXT_MONITORS=(--virtual-monitor 1920x1080 --virtual-monitor 1280x1024)
# Ubuntu releases the extension supports: the current and the previous LTS.
EXT_RELEASES=(26.04 24.04)

ext_uuid() { node -p 'JSON.parse(require("fs").readFileSync(process.argv[1], "utf8")).uuid' "$EXT_DIR/metadata.json"; }

# The packed extension, as `mise run ext:pack` writes it.
ext_zip() { echo "$ROOT/target/extension/$(ext_uuid).shell-extension.zip"; }

# Installs the tooling of the extension (TypeScript and the GNOME Shell types) when
# package-lock.json changed.
ext_deps() {
  local stamp="$EXT_DIR/node_modules/.package-lock.json"
  if [[ ! -f "$stamp" || "$EXT_DIR/package-lock.json" -nt "$stamp" ]]; then
    say "installing the extension's tooling"
    (cd "$EXT_DIR" && npm ci --no-audit --no-fund --silent)
    touch "$stamp"
  fi
}

# Prints the Ubuntu release to work with: the first argument, else $UDSPACE_UBUNTU, else the
# newest supported one. Refuses a release that is not supported.
ext_release() {
  local release="${1:-${UDSPACE_UBUNTU:-${EXT_RELEASES[0]}}}" known
  for known in "${EXT_RELEASES[@]}"; do
    [[ "$release" == "$known" ]] && { echo "$release"; return 0; }
  done
  die "Ubuntu $release is not supported; use one of: ${EXT_RELEASES[*]}"
}

# The name of the Lima virtual machine for a release, such as udspace-gnome-2604.
ext_vm() { echo "udspace-gnome-${1//./}"; }

# True when the machine itself runs GNOME Shell, so the extension is installed here, not in a
# virtual machine.
ext_local_shell() { [[ "$(uname -s)" == Linux ]] && command -v gnome-extensions >/dev/null 2>&1; }

# Helpers for the scripts that run in the virtual machine. They talk to the shell over its own
# D-Bus interface: the gnome-extensions command of GNOME 46 needs a service that does not start
# in a session without a screen.
read -r -d '' EXT_VM_HELPERS <<'HELPERS' || true
set -euo pipefail
EXT_SESSION="$HOME/.cache/udspace-session"
# Calls a method of the shell's extension interface in the session: ext_call <method> [args...].
ext_call() {
  DBUS_SESSION_BUS_ADDRESS="$(cat "$EXT_SESSION/bus")" gdbus call --session --timeout 5 \
    --dest org.gnome.Shell --object-path /org/gnome/Shell \
    --method "org.gnome.Shell.Extensions.$1" "${@:2}"
}
# True when the shell of the session answers on D-Bus within three seconds. The shell's own
# JavaScript reads the property, on the thread that stops when the shell hangs.
ext_answers() {
  [[ -s "$EXT_SESSION/bus" ]] || return 1
  DBUS_SESSION_BUS_ADDRESS="$(cat "$EXT_SESSION/bus")" gdbus call --session --timeout 3 \
    --dest org.gnome.Shell --object-path /org/gnome/Shell \
    --method org.freedesktop.DBus.Properties.Get org.gnome.Shell ShellVersion >/dev/null 2>&1
}
# Exits with a message unless a session runs and its shell answers.
ext_require_session() {
  [[ -s "$EXT_SESSION/bus" ]] && pgrep -f '^gnome-shell --headless' >/dev/null \
    || { echo "error: no session is running; start one with: mise run ext:session" >&2; exit 1; }
  ext_answers \
    || { echo "error: the session does not answer on D-Bus; start it again with: mise run ext:session" >&2; exit 1; }
}
# Prints the state of an extension: ACTIVE, INACTIVE, ERROR, OUT_OF_DATE, other, none (the shell
# does not know it) or "no answer" (the shell did not answer).
ext_state() {
  local info number
  info="$(ext_call GetExtensionInfo "$1" 2>/dev/null)" || { echo "no answer"; return 0; }
  number="$(grep -o "'state': <[0-9]*" <<<"$info" | grep -o '[0-9]*$')" || true
  case "$number" in
    1) echo ACTIVE ;; 2) echo INACTIVE ;; 3) echo ERROR ;; 4) echo OUT_OF_DATE ;;
    '') echo none ;; *) echo "other ($number)" ;;
  esac
}
# Waits up to ten seconds for an extension to reach a state: ext_wait <uuid> <state>.
ext_wait() {
  local deadline=$((SECONDS + 10)) state
  while true; do
    state="$(ext_state "$1")"
    [[ "$state" == "$2" ]] && return 0
    ((SECONDS < deadline)) || break
    sleep 0.1
  done
  if [[ "$state" == "no answer" ]]; then
    echo "error: the session stopped answering on D-Bus; start it again with: mise run ext:session" >&2
  else
    echo "error: the extension did not become $2; it is $state" >&2
  fi
  return 1
}
HELPERS

# Runs a command and stops it, with the processes it started, when it has not ended after a
# number of seconds: ext_limit <seconds> <command> [args...]. Standard input goes to the command.
# Returns the status of the command, or 124 when the time ran out.
ext_limit() {
  local seconds="$1" flag pid watcher status=0
  shift
  flag="${TMPDIR:-/tmp}/udspace-limit.$$.$RANDOM"
  "$@" <&0 &
  pid=$!
  (
    set +e
    deadline=$((SECONDS + seconds))
    while ((SECONDS < deadline)); do sleep 1; done
    touch "$flag"
    pkill -TERM -P "$pid"; kill -TERM "$pid"
    sleep 2
    pkill -KILL -P "$pid"; kill -KILL "$pid"
  ) </dev/null >/dev/null 2>&1 &
  watcher=$!
  wait "$pid" || status=$?
  kill "$watcher" 2>/dev/null || true
  wait "$watcher" 2>/dev/null || true
  if [[ -e "$flag" ]]; then
    rm -f "$flag"
    return 124
  fi
  return "$status"
}

# Runs a bash script, read from stdin, in the virtual machine, after the helpers above, and stops
# it after a number of seconds: ext_vm_run <vm> <seconds> [args...]. The time limit holds in the
# machine and here, so a call returns even when the machine or the session does not answer.
ext_vm_run() {
  local vm="$1" seconds="$2" script status=0
  shift 2
  script="$(cat)"
  ext_limit $((seconds + 15)) limactl shell --workdir / "$vm" \
    timeout --kill-after=5 "$seconds" bash -s -- "$@" <<<"$EXT_VM_HELPERS"$'\n'"$script" || status=$?
  if ((status == 124)); then
    echo "error: the script in $vm did not end within $seconds seconds; the virtual machine or its session does not answer" >&2
  fi
  return "$status"
}

# Creates, provisions and starts the virtual machine of a release when needed: ext_vm_up <release>.
ext_vm_up() {
  local release="$1" vm status
  vm="$(ext_vm "$release")"
  command -v limactl >/dev/null 2>&1 || die "the session runs in a Lima virtual machine; install Lima first (brew install lima)"
  # Lima itself has time limits too: a first create downloads an image of Ubuntu.
  status="$(ext_limit 30 limactl list --format '{{.Status}}' "$vm" 2>/dev/null </dev/null)" || {
    (($? != 124)) || die "limactl list did not answer within 30 seconds"
    status=""
  }
  if [[ -z "$status" ]]; then
    say "creating the virtual machine $vm (Ubuntu $release); the first time takes a few minutes"
    ext_limit 1800 limactl create --name="$vm" --tty=false --plain --cpus=4 --memory=4 --disk=20 \
      "template:ubuntu-$release" </dev/null || die "could not create $vm within 30 minutes"
    status=Stopped
  fi
  if [[ "$status" != Running ]]; then
    say "starting the virtual machine $vm"
    ext_limit 600 limactl start --tty=false "$vm" </dev/null || die "could not start $vm within 10 minutes"
  fi
  # GNOME Shell and what a headless session needs, without the rest of the desktop, and xprop,
  # the X11 client that keeps Xwayland running.
  ext_vm_run "$vm" 900 <<'SCRIPT'
set -euo pipefail
packages=(gnome-shell dbus dbus-user-session dconf-service xwayland unzip x11-utils)
missing=()
for package in "${packages[@]}"; do
  dpkg-query -W -f='${Status}' "$package" 2>/dev/null | grep -q 'ok installed' || missing+=("$package")
done
if ((${#missing[@]})); then
  sudo apt-get update -q
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -yq --no-install-recommends "${missing[@]}"
fi
SCRIPT
}
