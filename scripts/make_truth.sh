#!/bin/bash
# Dumps Lean's syntax trees (CMD lines of lean/dump_tree.lean) for the files listed in a list file.
# usage: make_truth.sh <package> <package-root> <out-dir> <list-file> [shard-index shard-count]
# env: LEAN_MATHLIB (required), LEAN_BIN (default: lean)
set -u
pkg=$1; root=$2; out=$3; list=$4; idx=${5:-0}; cnt=${6:-1}
: "${LEAN_MATHLIB:?LEAN_MATHLIB is not set}"
LEAN_BIN=${LEAN_BIN:-lean}
here="$(cd "$(dirname "$0")/.." && pwd)"
lp="$LEAN_MATHLIB/.lake/build/lib/lean"
for d in "$LEAN_MATHLIB"/.lake/packages/*; do
  if [ -d "$d/.lake/build/lib/lean" ] && [ -n "$(find "$d/.lake/build/lib/lean" -name '*.olean' -print -quit)" ]; then
    lp="$lp:$d/.lake/build/lib/lean"
  else
    echo "ERROR: no .olean for $(basename "$d"); imports would fail and produce broken trees" >&2; exit 1
  fi
done
export LEAN_PATH="$lp"
mkdir -p "$out/$pkg"
fail=0; n=0
while IFS= read -r rel; do
  n=$((n+1))
  [ $(( (n-1) % cnt )) -eq "$idx" ] || continue
  dst="$out/$pkg/$rel.txt"
  [ -s "$dst" ] && continue
  mkdir -p "$(dirname "$dst")"
  errf=$(mktemp)
  "$LEAN_BIN" --run "$here/lean/dump_tree.lean" "$root/$rel" 2>"$errf" | grep '^CMD ' > "$dst.tmp"
  rc=${PIPESTATUS[0]}
  if [ -s "$dst.tmp" ]; then mv "$dst.tmp" "$dst"; echo "OK   $rel"
  else rm -f "$dst.tmp"; echo "FAIL $rel (lean exit=$rc)"; head -c 1500 "$errf" | sed 's/^/    | /'; echo "$rel" >> "$out/$pkg.failures.txt"; fail=$((fail+1)); fi
  rm -f "$errf"
done < "$list"
echo "$pkg shard $idx/$cnt: failures=$fail"
[ "$fail" -eq 0 ]
