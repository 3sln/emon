#!/bin/sh
set -eu
: "${DATA:?set DATA to corpus/financial}"
icu=${ICU:-/opt/homebrew/opt/icu4c}
work=$(mktemp -d)
echo "Local inputs and binary in $work"
python3.12 speed.py "$DATA" "$work"
clang++ -std=c++17 -O3 -I"$icu/include" -L"$icu/lib" speed.cpp -licuuc -o "$work/bench"
"$work/bench" "$work/spans.tsv" "$work/receipts-en.tsv" "$work/receipts.tsv" "$work/finance.tsv" "$work/452.tsv" "$work/10000.tsv"
