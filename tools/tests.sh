# spotifast's own tests with the themes in it; results in tests.log
cd "$(dirname "$0")/../spotifast" || exit 1
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR="$(cygpath -m "$PWD")/target/tests" CARGO_PROFILE_DEV_DEBUG=0
cargo test --lib --no-default-features --features demo --no-fail-fast > ../tests.log 2>&1
echo "exit $?"
grep -E '^error' -A10 ../tests.log | head -40
grep -E '^test result|FAILED|panicked' ../tests.log | sort -u | cut -c1-200 | head -60
