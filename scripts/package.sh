#!/bin/sh
# Puts a built program in one file with the screen, the stories and the examples, then unpacks that file somewhere else and starts it.
#   scripts/package.sh <program> <file.tar.gz or file.zip>
# git archive takes only what is committed, so your own stories, settings and sessions can't get in.
set -eu
cd "$(dirname "$0")/.."
program=$1 file=$2
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
git -c core.autocrlf=false archive -o "$file" --prefix="storyajar-$version/" --add-file="$program" HEAD ui worlds examples LICENSE

root=$(pwd) out=$(mktemp -d) server=
trap 'test -z "$server" || kill "$server"; rm -rf "$out"' EXIT
case $file in *.zip) unzip -q "$file" -d "$out" ;; *) tar -xzf "$file" -C "$out" ;; esac
folder="$out/storyajar-$version"
test ! -e "$folder/sessions"
cd "$out" # not the folder it was unpacked to
PORT=0 "$folder/$(basename "$program")" > url & server=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do test -s url && break; sleep 1; done
url=$(tr -d '\r' < url)
curl -fsS "$url/" | grep -q '<title>StoryAjar</title>'
curl -fsS "$url/api/worlds" > worlds.json
for world in "$root"/worlds/*/world.json; do
  id=$(basename "$(dirname "$world")")
  (cd "$root" && git cat-file -e "HEAD:worlds/$id/world.json" 2>/dev/null) || continue
  grep -q "\"id\":\"$id\"" worlds.json || { echo "The story $id is missing." >&2; exit 1; }
done
echo "$file starts and lists its stories."
