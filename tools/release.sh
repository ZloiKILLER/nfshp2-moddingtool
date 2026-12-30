#!/bin/sh
# ModTool.exe for a release: built from the sources as they are, with none of the names of this computer's folders in it.
#     sh tools/release.sh        the exe's place is said at the end
cd "$(dirname "$0")/.." || exit 1
home=$(cygpath -w "$HOME")
here=$(cygpath -w "$PWD")
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/; s/\\\\/\//g')
RUSTFLAGS="--remap-path-prefix=$home=~ --remap-path-prefix=$here=. -C link-arg=/PDBALTPATH:ModTool.pdb" cargo build --release --locked -p modtool || exit 1
exe="$target/release/ModTool.exe"
python - "$exe" "$home" "$here" <<'END' || exit 1
import sys
b = open(sys.argv[1], "rb").read().lower()
found = [p for f in sys.argv[2:] for p in (f, f.replace("\\", "/")) for x in (p.lower().encode(), p.lower().encode("utf-16-le")) if x in b]
print("folders of this computer in the exe:", found or "none")
sys.exit(bool(found))
END
echo "$exe"
