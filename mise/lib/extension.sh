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
# Prints the state of an extension: ACTIVE, INACTIVE, ERROR, OUT_OF_DATE, other or none.
ext_state() {
  local number
  number="$(ext_call GetExtensionInfo "$1" 2>/dev/null | grep -o "'state': <[0-9]*" | grep -o '[0-9]*$')" || true
  case "$number" in
    1) echo ACTIVE ;; 2) echo INACTIVE ;; 3) echo ERROR ;; 4) echo OUT_OF_DATE ;;
    '') echo none ;; *) echo "other ($number)" ;;
  esac
}
# Waits up to ten seconds for an extension to reach a state: ext_wait <uuid> <state>.
ext_wait() {
  for _ in $(seq 100); do
    [[ "$(ext_state "$1")" == "$2" ]] && return 0
    sleep 0.1
  done
  echo "error: the extension did not become $2; it is $(ext_state "$1")" >&2
  return 1
}
HELPERS

# Runs a bash script, read from stdin, in the virtual machine, after the helpers above:
# ext_vm_run <vm> [args...].
ext_vm_run() {
  local vm="$1"; shift
  { printf '%s\n' "$EXT_VM_HELPERS"; cat; } | limactl shell --workdir / "$vm" bash -s -- "$@"
}

# Creates, provisions and starts the virtual machine of a release when needed: ext_vm_up <release>.
ext_vm_up() {
  local release="$1" vm status
  vm="$(ext_vm "$release")"
  command -v limactl >/dev/null 2>&1 || die "the session runs in a Lima virtual machine; install Lima first (brew install lima)"
  status="$(limactl list --format '{{.Status}}' "$vm" 2>/dev/null || true)"
  if [[ -z "$status" ]]; then
    say "creating the virtual machine $vm (Ubuntu $release); the first time takes a few minutes"
    limactl create --name="$vm" --tty=false --plain --cpus=4 --memory=4 --disk=20 "template:ubuntu-$release"
    status=Stopped
  fi
  if [[ "$status" != Running ]]; then
    say "starting the virtual machine $vm"
    limactl start --tty=false "$vm"
  fi
  # GNOME Shell and what a headless session needs, without the rest of the desktop.
  ext_vm_run "$vm" <<'SCRIPT'
set -euo pipefail
packages=(gnome-shell dbus dbus-user-session dconf-service xwayland unzip)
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
