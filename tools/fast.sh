# quick demo build for trying things: baseline/fast.exe
cd "$(dirname "$0")/../spotifast" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_INCREMENTAL=true
export CARGO_TARGET_DIR="$(cygpath -m "$PWD")/target/fast"
cargo build --release --no-default-features --features demo > ../build.log 2>&1
code=$?
grep -E '^error' -A14 ../build.log | head -${1:-90}
[ $code = 0 ] && mkdir -p ../baseline && cp target/fast/release/spotifast.exe ../baseline/fast.exe && echo built
exit $code
