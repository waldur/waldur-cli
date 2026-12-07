#!/bin/bash
# Prepare a waldur-cli release: bump the version, check the build, then commit
# and tag it locally. Pushing is left to you, after reviewing the commit.
#
# A release changes exactly three lines: the version in Cargo.toml, the
# waldur-cli entry in Cargo.lock, and the "version" field of the command spec
# embedded in src/schema.rs (what `waldur-cli schema` reports). The script
# refuses to commit anything else.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"

# ── Usage ──────────────────────────────────────────────────────────────────
if [ $# -lt 1 ]; then
    echo "Usage: $0 <VERSION>"
    echo "Example: $0 0.9.0  or  $0 0.9.0-rc.1"
    exit 1
fi

VERSION=$1
TAG="v$VERSION"

# ── Validate version format ───────────────────────────────────────────────
# A -rc.N version makes cargo-dist publish a GitHub pre-release, which
# `waldur-cli update` and the installers' "latest" download skip.
if ! echo "$VERSION" | grep -qE '^[0-9]+\.[0-9]+\.[0-9]+(-rc\.[0-9]+)?$'; then
    echo "Error: version '$VERSION' must be in X.Y.Z or X.Y.Z-rc.N format (no leading 'v')."
    exit 1
fi

# ── Pre-flight checks ────────────────────────────────────────────────────
cd "$PROJECT_DIR"

BRANCH=$(git branch --show-current)
if [ "$BRANCH" != "main" ]; then
    echo "Warning: you are on '${BRANCH:-a detached HEAD}', not 'main'."
    read -r -p "Continue anyway? [y/N] " choice
    [ "$choice" = "y" ] || [ "$choice" = "Y" ] || exit 1
fi

if ! git diff --quiet || ! git diff --cached --quiet; then
    echo "Error: working tree is not clean. Commit or stash changes first."
    exit 1
fi

# Releasing from a stale branch silently cuts the release without whatever was
# merged upstream, so refresh and compare before going any further. Fetching
# tags first also lets the duplicate-tag check below see tags pushed elsewhere.
REMOTE="${RELEASE_REMOTE:-origin}"
if ! git fetch --quiet --tags "$REMOTE" 2>/dev/null; then
    echo "Warning: could not fetch from '$REMOTE'; cannot tell whether"
    echo "'$BRANCH' is up to date."
    read -r -p "Continue anyway? [y/N] " choice
    [ "$choice" = "y" ] || [ "$choice" = "Y" ] || exit 1
elif [ -n "$BRANCH" ] && git rev-parse --verify --quiet "$REMOTE/$BRANCH" >/dev/null; then
    COUNTS=$(git rev-list --left-right --count "$REMOTE/$BRANCH...HEAD")
    BEHIND=$(echo "$COUNTS" | cut -f1)
    AHEAD=$(echo "$COUNTS" | cut -f2)
    if [ "$BEHIND" -gt 0 ] && [ "$AHEAD" -gt 0 ]; then
        echo "Error: '$BRANCH' has diverged from '$REMOTE/$BRANCH'"
        echo "  ($AHEAD local commit(s), $BEHIND remote commit(s))."
        echo "Reconcile them before releasing."
        exit 1
    elif [ "$BEHIND" -gt 0 ]; then
        echo "Error: '$BRANCH' is $BEHIND commit(s) behind '$REMOTE/$BRANCH'."
        echo "The release would be cut without them. Run:"
        echo "  git pull --ff-only $REMOTE $BRANCH"
        exit 1
    elif [ "$AHEAD" -gt 0 ]; then
        echo "Warning: '$BRANCH' is $AHEAD commit(s) ahead of"
        echo "'$REMOTE/$BRANCH'; those commits are not pushed yet."
        read -r -p "Continue anyway? [y/N] " choice
        [ "$choice" = "y" ] || [ "$choice" = "Y" ] || exit 1
    fi
else
    echo "Warning: '$REMOTE/${BRANCH:-HEAD}' does not exist; skipping the up-to-date check."
fi

if git rev-parse --verify --quiet "refs/tags/$TAG" >/dev/null; then
    echo "Error: tag '$TAG' already exists."
    exit 1
fi

# The [package] version: the first `version = "..."` line in Cargo.toml.
CURRENT=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
if [ -z "$CURRENT" ]; then
    echo "Error: could not read the current version from Cargo.toml."
    exit 1
fi
# Semver order, where X.Y.Z-rc.N comes *before* X.Y.Z (sort -V alone gets
# that backwards): compare X.Y.Z first, and only within the same X.Y.Z look at
# the rc number, a final release counting as higher than any rc.
is_newer() { # <new> <current>
    local new_base=${1%%-rc.*} cur_base=${2%%-rc.*}
    if [ "$new_base" != "$cur_base" ]; then
        [ "$(printf '%s\n%s\n' "$new_base" "$cur_base" | sort -V | tail -1)" = "$new_base" ]
        return
    fi
    case "$2" in *-rc.*) ;; *) return 1 ;; esac # same X.Y.Z, current is final
    case "$1" in *-rc.*) ;; *) return 0 ;; esac # final after its rcs
    [ "${1##*-rc.}" -gt "${2##*-rc.}" ]
}
if ! is_newer "$VERSION" "$CURRENT"; then
    echo "Error: $VERSION is not newer than the current version $CURRENT."
    exit 1
fi

echo "=== Releasing waldur-cli $CURRENT -> $VERSION ($TAG) ==="
echo ""

# ── Step 1: Bump versions ────────────────────────────────────────────────
echo "[1/4] Bumping versions..."
# Cargo.toml: only the first `version =` line, the [package] one, never a
# dependency's.
awk -v new="$VERSION" '!done && /^version = "/ { print "version = \"" new "\""; done = 1; next } { print }' \
    Cargo.toml > Cargo.toml.release && mv Cargo.toml.release Cargo.toml
# Cargo.lock: records the workspace package's new version and nothing else
# (`--workspace` doesn't touch any dependency).
cargo update --workspace --quiet
# src/schema.rs: generated, but its version field is copied from Cargo.toml at
# generation time. Editing that one line gives exactly what regenerating with
# waldur-cli-generator would, without needing its checkout or an OpenAPI schema.
if [ "$(grep -c "^  \"version\": \"$CURRENT\"$" src/schema.rs)" != 1 ]; then
    echo "Error: expected exactly one '\"version\": \"$CURRENT\"' line in src/schema.rs."
    git checkout -- Cargo.toml Cargo.lock
    exit 1
fi
sed -i.release "s/^  \"version\": \"$CURRENT\"$/  \"version\": \"$VERSION\"/" src/schema.rs
rm -f src/schema.rs.release

# Exactly one line in each of the three files, or something unexpected
# happened (a dependency bump in Cargo.lock, say) -- don't release that.
CHANGED=$(git diff --numstat | awk '{ print $1 "\t" $2 "\t" $3 }' | sort)
EXPECTED=$(printf '1\t1\tCargo.lock\n1\t1\tCargo.toml\n1\t1\tsrc/schema.rs')
if [ "$CHANGED" != "$EXPECTED" ]; then
    echo "Error: the version bump changed more than the three version lines:"
    git diff --stat
    echo "Nothing was committed. Inspect with 'git diff', then 'git checkout -- .' to undo."
    exit 1
fi
echo ""

# ── Step 2: Check the build ──────────────────────────────────────────────
# The same checks as CI, so a tag never points at a commit that doesn't build:
# the tag push publishes binaries straight away.
echo "[2/4] Building and testing..."
cargo build --locked --quiet
cargo test --locked --quiet
cargo clippy --all-targets --locked --quiet
REPORTED=$(cargo run --locked --quiet -- --version)
if [ "$REPORTED" != "waldur-cli $VERSION" ]; then
    echo "Error: the built binary reports '$REPORTED', expected 'waldur-cli $VERSION'."
    exit 1
fi
echo ""

# ── Step 3: Commit ────────────────────────────────────────────────────────
echo "[3/4] Committing release..."
git add Cargo.toml Cargo.lock src/schema.rs
git commit --quiet -m "chore: release $TAG"
git log --oneline -1
echo ""

# ── Step 4: Tag ───────────────────────────────────────────────────────────
echo "[4/4] Tagging $TAG..."
git tag "$TAG"
echo ""

echo "=== Release $TAG prepared ==="
echo ""
echo "Review the commit and tag, then push both to GitLab:"
echo "  git push $REMOTE main && git push $REMOTE $TAG"
echo ""
echo "GitLab's push mirror copies them to github.com/waldur/waldur-cli, which can take"
echo "several minutes. There the tag starts the release workflow that builds and"
echo "publishes the binaries. Check the result: https://github.com/waldur/waldur-cli/releases"
