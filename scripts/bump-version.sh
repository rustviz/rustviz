#!/usr/bin/env bash
# Bump the synchronized version of all five published RustViz crates.
#
# The five published crates share one `vX.Y.Z` version. One tag publishes them all from
# `.github/workflows/publish.yml`, so the five Cargo.toml manifests
# must be in lockstep before tagging — the publish workflow rejects
# the tag otherwise.
#
# Usage:
#   scripts/bump-version.sh           # next minor, same major: 2.3.0 -> 2.4.0
#   scripts/bump-version.sh 5         # set the minor, same major: -> 2.5.0
#   scripts/bump-version.sh 2.1.2     # set a full version (patch or major bump)
#
# What it edits:
#   - rustviz-plugin/Cargo.toml             (package version)
#   - rustviz-lib/Cargo.toml                (package version)
#   - rustviz-cli/Cargo.toml                (package version + rustviz-lib path-dep pin)
#   - mdbook-rustviz/Cargo.toml             (package version + rustviz-lib path-dep pin)
#   - rustviz/Cargo.toml                    (package version + rustviz-lib and rustviz-cli path-dep pins)
#   - Cargo.lock                            (refreshed via `cargo update -w`)
#
# After this runs, review the diff, commit, push to main, then once
# merged tag `vX.Y.Z` and push the tag.

set -euo pipefail
cd "$(dirname "$0")/.."

CURRENT=$(grep -m1 '^version = ' rustviz-lib/Cargo.toml | sed -E 's/^version = "(.+)"/\1/')
CURRENT_MAJOR=$(echo "$CURRENT" | awk -F. '{print $1}')
CURRENT_Y=$(echo "$CURRENT" | awk -F. '{print $2}')

# SemVer numeric components may be zero, but cannot start with zero.
COMPONENT='(0|[1-9][0-9]*)'
if [ $# -ge 1 ] && [[ "$1" =~ ^${COMPONENT}\.${COMPONENT}\.${COMPONENT}$ ]]; then
    NEW="$1"
else
    if [ $# -ge 1 ]; then
        NEW_Y="$1"
    else
        NEW_Y=$((CURRENT_Y + 1))
    fi
    # Guard against typos like `bump-version.sh v5` or non-integer args.
    if ! [[ "$NEW_Y" =~ ^${COMPONENT}$ ]]; then
        echo "error: expected X.Y.Z or a non-negative integer minor, with no leading zeroes (got: $NEW_Y)" >&2
        exit 2
    fi
    NEW="${CURRENT_MAJOR}.${NEW_Y}.0"
fi

if [ "$NEW" = "$CURRENT" ]; then
    echo "current version is already ${NEW}; nothing to do" >&2
    exit 0
fi

echo "Bumping ${CURRENT} -> ${NEW}"
echo

python3 - "$NEW" <<'PY'
import re
import sys
import pathlib

new = sys.argv[1]
crates = ['rustviz-plugin', 'rustviz-lib', 'rustviz-cli', 'mdbook-rustviz', 'rustviz']

# 1. Bump [package] version in each manifest. The first `^version = "X"`
#    line in each file is the package version (others, like
#    `[dependencies.clap]\nversion = "..."`, are dep specs and we
#    don't touch them; the path-dep on rustviz-lib gets handled
#    separately below).
for c in crates:
    p = pathlib.Path(c) / 'Cargo.toml'
    text = p.read_text()
    new_text, n = re.subn(
        r'(?m)^(version = ")[^"]+(")',
        lambda m: m.group(1) + new + m.group(2),
        text,
        count=1,
    )
    if n != 1:
        print(f"error: didn't find ^version line in {p}", file=sys.stderr)
        sys.exit(1)
    p.write_text(new_text)
    print(f"  {c}: package version -> {new}")

# 2. Crates that depend on rustviz-lib via `path = "..", version = ".."`
#    pin the version so cargo publish accepts the manifest. Bump that
#    pin to the new release version.
# rustviz depends on rustviz-lib and rustviz-cli (path-dep pins on both).
for c, dep in [('rustviz-cli', 'rustviz-lib'), ('mdbook-rustviz', 'rustviz-lib'),
               ('rustviz', 'rustviz-lib'), ('rustviz', 'rustviz-cli')]:
    p = pathlib.Path(c) / 'Cargo.toml'
    text = p.read_text()
    new_text, n = re.subn(
        r'(' + dep + r'\s*=\s*\{[^}]*version\s*=\s*")[^"]+(")',
        lambda m: m.group(1) + new + m.group(2),
        text,
    )
    if n != 1:
        print(f"error: didn't find {dep} version pin in {p}", file=sys.stderr)
        sys.exit(1)
    p.write_text(new_text)
    print(f"  {c}: {dep} path-dep pin -> {new}")
PY

echo
echo "Refreshing Cargo.lock..."
cargo update -w >/dev/null

echo
echo "Done. Review the diff, then:"
echo "  git add -A && git commit -m 'Bump RustViz to v${NEW}'"
echo "  # push the commit, get it merged to main, then:"
echo "  git tag v${NEW} && git push origin v${NEW}"
echo "  # the v${NEW} tag triggers .github/workflows/publish.yml,"
echo "  # which publishes all five crates to crates.io in dep order."
