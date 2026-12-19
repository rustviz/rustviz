#!/bin/bash
# Invoke via reproduce.sh, with a fresh destination. No VCS metadata is copied.
set -euo pipefail
test -s "$R/base-src/rust-toolchain.toml"
test ! -e "$R/base-root"
(cd "$R/base-src" && cargo install --locked --path rustviz-plugin --root "$R/base-root" --target-dir "$R/base-target" --force -j6) >"$B/base-install" 2>&1 || { tail -50 "$B/base-install";exit 1; }
sha256sum "$R/base-root"/bin/{cargo-rv-plugin,rv-plugin-driver}
bash "$A/render-set.sh" "$R/base-root" start examples normal generated >"$B/start-render.log"
cat "$B/start-render.log"
bash "$A/replay-base-results.sh"
