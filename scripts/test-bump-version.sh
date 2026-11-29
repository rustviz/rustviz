#!/usr/bin/env bash
# Exercise the release script without rewriting this checkout.
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/scripts" "$work/bin"
cp scripts/bump-version.sh "$work/scripts/"
files=(Cargo.lock)
for crate in rustviz-plugin rustviz-lib rustviz-cli mdbook-rustviz rustviz; do
    mkdir "$work/$crate"
    files+=("$crate/Cargo.toml")
done
cat > "$work/bin/cargo" <<'SH'
#!/usr/bin/env bash
printf '%s\n' "$*" > cargo-args
SH
chmod +x "$work/bin/cargo"

reset_fixture() {
    for file in "${files[@]}"; do
        cp "$file" "$work/$file"
    done
    rm -f "$work/cargo-args"
}

bump() {
    PATH="$work/bin:$PATH" bash "$work/scripts/bump-version.sh" "$@"
}

failed=0
for version in 2.1.02 02.1.0 2.01.0 05 v5; do
    reset_fixture
    status=0
    bump "$version" > "$work/output" 2>&1 || status=$?
    if [[ "$status" != 2 || -e "$work/cargo-args" ]]; then
        printf 'Expected %s to be rejected before running Cargo (exit %s)\n' "$version" "$status" >&2
        failed=1
    fi
    for file in "${files[@]}"; do
        if ! cmp -s "$file" "$work/$file"; then
            printf '%s changed after passing invalid version %s\n' "$file" "$version" >&2
            failed=1
        fi
    done
done

for version in 2.2.0 10.0.1; do
    reset_fixture
    # These must remain bump cases when the checkout reaches either version.
    sed 's/^version = ".*"/version = "2.1.1"/' rustviz-lib/Cargo.toml > "$work/rustviz-lib/Cargo.toml"
    bump "$version"
    test "$(cat "$work/cargo-args")" = 'update -w'
    for file in "${files[@]:1}"; do
        test "$(grep -m1 '^version = ' "$work/$file")" = "version = \"$version\""
    done
    for crate in rustviz-cli mdbook-rustviz rustviz; do
        grep -Fq "rustviz-lib = { path = \"../rustviz-lib\", version = \"$version\" }" "$work/$crate/Cargo.toml"
    done
    grep -Fq "rustviz-cli = { path = \"../rustviz-cli\", version = \"$version\" }" "$work/rustviz/Cargo.toml"
done

exit "$failed"
