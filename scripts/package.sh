#!/bin/sh
# Puts a built program in one file with the screen, the stories and the examples, then unpacks that file somewhere else and starts it.
#   scripts/package.sh <program> <file.tar.gz or file.zip> [target, if it was built for another system]
# git archive takes only what is committed, so your own stories, settings and sessions can't get in.
set -eu
cd "$(dirname "$0")/.."
program=$1 file=$2
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
stories=$(git ls-tree -d --name-only HEAD:worlds) out=$(mktemp -d) server=
trap 'test -z "$server" || kill "$server"; sleep 1; rm -rf "$out" || true' EXIT
untar=tar; test -z "${SYSTEMROOT:-}" || untar=$(cygpath "$SYSTEMROOT")/System32/tar.exe # the one Windows users have, which opens zip files

# The licenses of the libraries inside the program ask for their text to travel with it.
notices="$out/THIRD-PARTY-LICENSES.txt"
cargo tree --locked -e normal --target "${3:-$(rustc -vV | sed -n 's/^host: //p')}" --prefix none -f '{p}' | cut -d' ' -f1,2 | sort -u | grep -v '^storyajar ' > "$out/crates"
test -s "$out/crates"
while read -r name v; do
  printf '\n==== %s %s ====\n\n' "$name" "$v"
  find "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$name-${v#v}" -maxdepth 1 -type f \( -iname '*licen[sc]e*' -o -iname 'copying*' -o -iname 'notice*' \) -exec cat {} + > "$out/text"
  test -s "$out/text" || { echo "$name has no license file." >&2; exit 1; }
  cat "$out/text"
done < "$out/crates" > "$notices"
library="$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" # Rust's own library, and musl in the Linux file
test -s "$library"

git -c core.autocrlf=false archive -o "$file" --prefix="storyajar-$version/" --add-file="$program" --add-file="$notices" --add-file="$library" --add-file=scripts/README.txt HEAD ui worlds examples LICENSE
"$untar" -xf "$file" -C "$out"
folder="$out/storyajar-$version"
test ! -e "$folder/sessions"; test -s "$folder/THIRD-PARTY-LICENSES.txt"
cd "$out" # not the folder it was unpacked to
PORT=0 "$folder/$(basename "$program")" > url & server=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do test -s url && break; sleep 1; done
url=$(tr -d '\r' < url)
curl -fsS "$url/" | grep -q '<title>StoryAjar</title>'
curl -fsS "$url/api/worlds" > worlds.json
for id in $stories; do grep -q "\"id\":\"$id\"" worlds.json || { echo "The story $id is missing." >&2; exit 1; }; done
echo "$file starts and lists its stories."
