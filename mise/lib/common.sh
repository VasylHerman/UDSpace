# Shared helpers for task scripts. Source it: . "$(dirname "$0")/<path>/lib/common.sh"
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
REPO_SLUG="${UDSPACE_REPO:-vasylherman/udspace}"
TAP_SLUG="${UDSPACE_TAP:-vasylherman/homebrew-tap}"

die() { echo "error: $*" >&2; exit 1; }
say() { echo "==> $*"; }

require_clean_tree() {
  [[ -z "$(git -C "$ROOT" status --porcelain)" ]] || die "the working tree has uncommitted changes; commit or stash them first"
}

current_branch() { git -C "$ROOT" branch --show-current; }

# Version of the workspace, read from the root Cargo.toml.
workspace_version() {
  sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml"
}
