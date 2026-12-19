#!/usr/bin/env bash
# tools/update_nightly.sh — move the pinned nightly in rust-toolchain.toml to the
# newest nightly that has every component we need (rust-src, clippy).
#
#   make update-rust-nightly
#
# Tries nightly-<today, UTC>, then earlier days (today's may not be published yet,
# and some nightlies ship without clippy). Does not touch anything else: after a
# bump, run `make && make test && make check`, and record the new pin in PLAN.md
# (AGENTS.md "Nightly drift") before committing.
set -euo pipefail
cd "$(dirname "$0")/.."

FILE=rust-toolchain.toml
old=$(sed -n 's/^channel *= *"\(nightly-[0-9-]*\)".*/\1/p' "$FILE")
[ -n "$old" ] || { echo "ERROR: no channel = \"nightly-YYYY-MM-DD\" in $FILE" >&2; exit 1; }

new=
for i in $(seq 0 14); do
    cand=nightly-$(date -u -d "-$i day" +%F)
    if [ "$cand" = "$old" ]; then
        echo "Already on the newest usable nightly: $old"
        exit 0
    fi
    echo "Trying $cand ..."
    # Fails if the nightly does not exist or lacks a component: try the day before.
    if rustup toolchain install "$cand" --profile minimal \
        --component rust-src,clippy >/dev/null 2>&1; then
        new=$cand
        break
    fi
done
[ -n "$new" ] || { echo "ERROR: no usable nightly in the last 15 days" >&2; exit 1; }

sed -i "s/^channel *= *\"nightly-[0-9-]*\"/channel = \"$new\"/" "$FILE"
echo
echo "Pinned $new in $FILE (was $old): $(rustc +"$new" -V)"
echo "Next: make && make test && make check, then note the bump in PLAN.md."
echo "To undo: git checkout -- $FILE"
