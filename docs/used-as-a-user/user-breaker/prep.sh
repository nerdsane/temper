#!/bin/bash
# Once, on the built tree: the generator (as docs/AUTHORING-PILOT.md runs it), the bucket, a first life, admission, a second life.
export PATH=$HOME/.cargo/bin:$HOME/opt/bin:$PATH
cd ~/wt/user-breaker
git log --oneline -1
cargo build -q -p temper-check -p temper-ir 2>&1 | grep -E "^error" | head
mkdir -p ~/ub2/fill
rustc --edition 2024 -o ~/ub2/fill/fill -L dependency=target/debug/deps --extern temper_check=target/debug/libtemper_check.rlib --extern temper_ir=target/debug/libtemper_ir.rlib checks/authoring-pilot/fill.rs 2>&1 | tail -3
mkdir -p ~/ub2/try
for a in tally seat; do ~/ub2/fill/fill ~/ub2/h/apps/$a.qnt ~/ub2/h/apps/$a.full.qnt ~/ub2/try/$a.read; echo "$a fill exit $?"; cat ~/ub2/try/$a.read; done
bash ~/ub2/h/up.sh ~/ub2/run ub2-s3 21443 2>&1 | tail -1
export UB_RUN=~/ub2/run UB_PORT=21490 UB_BPORT=21443 UB_BUCKET=ubreak2
cd ~/ub2/h
timeout 280 python3 boot1.py tally seat 2>&1 | grep -v -E "EC key" | cut -c1-300
timeout 400 python3 boot2.py 2>&1 | cut -c1-700
grep -c hash ~/ub2/run/state.json
