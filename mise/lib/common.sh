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

# Version of the workspace, read from the root Cargo.toml.
workspace_version() {
  sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml"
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
