# shot.sh <name> <profile folder> <page> [more demo options]: writes shots/<name>.png in the work folder
root=$(cd "$(dirname "$0")/.." && pwd -W 2>/dev/null || pwd)
work=${WORK:-$root/work}
name=$1; profile=$2; page=$3; shift 3
mkdir -p "$work/shots"
rm -rf "$work/run-$name" "$work/shots/$name.png"; cp -r "$work/$profile" "$work/run-$name"
RUST_LOG=spotifast=debug timeout ${LIMIT:-60} "$root/baseline/fast.exe" --demo --demo-data "$work/run-$name" --demo-page $page --demo-size ${SIZE:-1280x800} --demo-shot-delay ${DELAY:-9000} "$@" --demo-shot "$work/shots/$name.png" > "$work/shots/$name.log" 2>&1
echo "$name exit $?"; grep -hiE 'panick|spice' "$work/shots/$name.log" | grep -v 'spice cost' | cut -c1-200 | tail -${LINES_LOG:-4}
