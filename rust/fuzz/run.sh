#!/bin/sh
# ./run.sh <target> [seconds]: builds one fuzz target and runs it. See README.md.
set -eu
target=$1
seconds=${2:-420}
cd "$(dirname "$0")"
CARGO_TARGET_DIR=$HOME/.cache/method-target/screepub/fuzz
export CARGO_TARGET_DIR

(cd ../.. && python3 -I scripts/check-crate-ages.py --lock rust/fuzz/Cargo.lock)

# cargo-fuzz has no --locked of its own, so it is handed a cargo that has.
PATH=$PWD/bin:$PATH
export PATH
mkdir -p "corpus/$target"
cargo-fuzz fuzz run -s none --fuzz-dir . "$target" "corpus/$target" ../../tests/fixtures -- \
  -dict=pdf.dict -max_len=200000 -rss_limit_mb=2048 -timeout=40 -max_total_time="$seconds"
