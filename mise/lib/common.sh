# Shared helpers for task scripts. Source it: . "$(dirname "$0")/<path>/lib/common.sh"
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
REPO_SLUG="${UDSPACE_REPO:-VasylHerman/UDSpace}"
TAP_SLUG="${UDSPACE_TAP:-vasylherman/homebrew-tap}"

die() { echo "error: $*" >&2; exit 1; }
say() { echo "==> $*"; }

require_clean_tree() {
  [[ -z "$(git -C "$ROOT" status --porcelain)" ]] || die "the working tree has uncommitted changes; commit or stash them first"
}

current_branch() { git -C "$ROOT" branch --show-current; }

# Releasing, signing and publishing run only in the main checkout. A linked worktree belongs to
# a worker agent, which hands its branch back instead of shipping it.
require_main_checkout() {
  [[ "$(git -C "$ROOT" rev-parse --absolute-git-dir)" == "$(git -C "$ROOT" rev-parse --path-format=absolute --git-common-dir)" ]] \
    || die "this task runs only in the main checkout, not in a worktree"
}

# Prints the branch name for an open issue: "<number>-<slug of the title>".
issue_branch() {
  local issue="$1" title slug
  title="$(gh issue view "$issue" -R "$REPO_SLUG" --json title,state -q 'select(.state=="OPEN") | .title')" \
    || die "cannot read issue #$issue"
  [[ -n "$title" ]] || die "issue #$issue is not open"
  slug="$(printf '%s' "$title" | tr '[:upper:]' '[:lower:]' | sed -E 's/[^a-z0-9]+/-/g; s/^-+|-+$//g' | cut -c1-40 | sed -E 's/-+$//')"
  echo "$issue-$slug"
}

# Prints the local branch that belongs to an issue, or nothing.
branch_of_issue() {
  git -C "$ROOT" for-each-ref --format='%(refname:short)' "refs/heads/$1-*" | head -1
}

# Prints the path of the worktree that has a branch checked out, or nothing.
worktree_of_branch() {
  git -C "$ROOT" worktree list --porcelain | awk -v ref="refs/heads/$1" '/^worktree /{path=substr($0,10)} $1=="branch" && $2==ref {print path}'
}

# Version of the workspace, read from the root Cargo.toml.
workspace_version() {
  sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml"
}

# Prints the name of the container volume that holds the Linux build of a checkout:
# linux_target_volume <path of the checkout>. The main checkout keeps one volume for good; every
# worktree gets its own, named after its path, so two checkouts never share build files.
linux_target_volume() {
  local checkout="$1"
  if [[ "$(git -C "$checkout" rev-parse --absolute-git-dir)" == "$(git -C "$checkout" rev-parse --path-format=absolute --git-common-dir)" ]]; then
    echo "udspace-linux-target"
  else
    echo "udspace-linux-target-$(printf '%s' "$checkout" | shasum -a 256 | cut -c1-12)"
  fi
}

# Starts a coding agent in a Herdr pane: start_agent <name> <pane> <settings-file> <model>.
# The shell of a new pane needs a moment before it takes a command, and a start before that is
# refused as busy. So a busy pane is tried again, for up to $UDSPACE_AGENT_START_SECONDS seconds
# (20 by default). Returns 1 with the last answer of Herdr on stderr when the agent did not start.
start_agent() {
  local name="$1" pane="$2" settings="$3" model="$4" answer
  local deadline=$((SECONDS + ${UDSPACE_AGENT_START_SECONDS:-20}))
  while true; do
    if answer="$(herdr agent start "$name" --kind claude --pane "$pane" -- --model "$model" --settings "$settings" 2>&1)"; then
      return 0
    fi
    if [[ "$answer" != *agent_pane_busy* ]] || ((SECONDS >= deadline)); then
      echo "$answer" >&2
      return 1
    fi
    sleep 0.5
  done
}

# Identity of the macOS application. The Accessibility permission is tied to the bundle
# identifier and the signing certificate: changing either makes every user grant it again.
BUNDLE_ID="io.github.vasylherman.UDSpace"
MIN_MACOS="26.0"
SIGN_IDENTITY_NAME="UDSpace Self-Signed"
SIGN_KEYCHAIN="$HOME/Library/Keychains/udspace-signing.keychain-db"
SIGN_SECRET_SERVICE="udspace-signing-keychain"

# Prints the identity to sign with. Order: $UDSPACE_SIGN_IDENTITY, the self-signed certificate
# made by `mise run sign:setup`, then "-" (ad hoc: the permission is lost on every build).
signing_identity() {
  if [[ -n "${UDSPACE_SIGN_IDENTITY:-}" ]]; then
    echo "$UDSPACE_SIGN_IDENTITY"
  elif [[ -f "$SIGN_KEYCHAIN" ]] && security find-certificate -c "$SIGN_IDENTITY_NAME" "$SIGN_KEYCHAIN" >/dev/null 2>&1; then
    echo "$SIGN_IDENTITY_NAME"
  else
    echo "-"
  fi
}

# Unlocks the signing keychain with the password kept in the login keychain.
unlock_signing_keychain() {
  local password
  password="$(security find-generic-password -s "$SIGN_SECRET_SERVICE" -w 2>/dev/null)" \
    || die "the password of the signing keychain is missing; run: mise run sign:setup"
  security unlock-keychain -p "$password" "$SIGN_KEYCHAIN"
}
