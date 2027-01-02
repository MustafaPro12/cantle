#!/usr/bin/env bash
# Runs every benchmark in this directory and prints the median wall-clock time.
#
#   benchmarks/run.sh <cantle-binary> [runs] [label]
#
# Example: benchmarks/run.sh compiler/target/release/cantle 3 baseline
#
# Wall-clock time of the whole `cantle run <file>` process is measured, so the
# numbers include parsing and interpreter startup (about 3 ms, the same for
# every run).
set -u

BIN=${1:?usage: run.sh <cantle-binary> [runs] [label]}
RUNS=${2:-3}
LABEL=${3:-run}

DIR=$(cd "$(dirname "$0")" && pwd)
BENCHES="fib loop calls methods lists"

printf 'label=%s binary=%s runs=%s\n' "$LABEL" "$BIN" "$RUNS"
printf '%-8s %10s %10s %10s %10s %8s\n' bench run1 run2 run3 median output

for b in $BENCHES; do
    times=()
    out=""
    for _ in $(seq 1 "$RUNS"); do
        start=$(date +%s%N)
        out=$("$BIN" run "$DIR/$b.cnt")
        end=$(date +%s%N)
        ms=$(awk -v s="$start" -v e="$end" 'BEGIN { printf "%.0f", (e - s) / 1000000 }')
        times+=("$ms")
    done
    sorted=$(printf '%s\n' "${times[@]}" | sort -n)
    median=$(printf '%s\n' "$sorted" | sed -n "$(( (RUNS + 1) / 2 ))p")
    seconds=$(awk -v m="$median" 'BEGIN { printf "%.3f", m / 1000 }')
    printf '%-8s %10s %10s %10s %10s %8s\n' \
        "$b" "${times[0]}" "${times[1]:-}" "${times[2]:-}" "$seconds" "$out"
done
