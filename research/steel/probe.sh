#!/bin/bash
# From research/steel, run each fixed probe in a disposable process.
set -eu
ulimit -c 0
export STEEL_HOME="$PWD/target"
cd fixture
worker=../target/debug/scheme-research
for probe in fs process tcp native import outside syntax loop memory compile macro; do
  timeout -k 1 12 "$worker" "$probe"
done
status=0
timeout -k 1 12 "$worker" capped || status=$?
echo "capped exit $status (expected SIGABRT)"
test "$status" -eq 134
timeout -k 1 12 "$worker" import
