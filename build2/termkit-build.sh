#!/bin/bash
# Fetches and builds the terminal tools from crates.io with the locked, checksummed versions.
cd "$(dirname "$0")"; mkdir -p termkit && cd termkit; export CARGO_HOME=$PWD/cargo-home PATH=$(cd ../../toolchain/bin && pwd):$PATH CARGO_TARGET_DIR=$PWD/target
for p in ripgrep fd-find bat bottom cargo-audit cargo-deny; do cargo install --locked -j 4 --root $PWD/out $p >log-$p.txt 2>&1; echo "$p $?"; done; echo ALLDONE
