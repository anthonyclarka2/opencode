#!/bin/bash
# Run from research/steel. Use only the checked-in inputs.
set -eu
export STEEL_HOME="$PWD/target"
worker="$PWD/target/debug/scheme-research"
cd fixture
for probe in import outside process loop; do
  timeout -k 1 8 sandbox-exec -D "OUTSIDE=$(dirname "$PWD")/outside.scm" -f ../worker.sb "$worker" "$probe"
done
