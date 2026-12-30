#!/bin/sh
# Every test of the workspace, each file of them as a process of its own at the same time: half a minute instead of two.
cd "$(dirname "$0")/.." || exit 1
tmp=$(mktemp -d)
cargo test --profile quick --workspace --no-run --message-format=json 2>"$tmp/build" |
    grep '"test":true' | grep -o '"executable":"[^"]*"' | sed 's/"executable":"//; s/"$//; s/\\\\/\//g' >"$tmp/exes"
[ -s "$tmp/exes" ] || { cat "$tmp/build"; exit 1; }
n=0
while read -r exe; do
    n=$((n + 1))
    case "$exe" in *ModTool*) dir=crates/modtool ;; *) dir=crates/hp2 ;; esac
    (cd $dir && "$exe" >"$tmp/$n.log" 2>&1 || touch "$tmp/bad"
     echo "$(basename "$exe" .exe): $(grep '^test result' "$tmp/$n.log")") &
done <"$tmp/exes"
wait
grep -h 'panicked' -A6 "$tmp"/*.log
code=0
[ -e "$tmp/bad" ] && code=1
rm -r "$tmp"
exit $code
