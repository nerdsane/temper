#!/bin/bash
# admit.sh <app name>: the generator, then the production admission, each timed. <app> is apps/<app>.qnt
cd ~/user-big-app; name=$1; root=$HOME/wt/user-big-app
export PATH=$HOME/.cargo/bin:$PATH
tools=$HOME/opt/solvers:$(cd $root && dirname $(rustup which rustc)):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$root/target/debug:$PATH
mkdir -p s st
a=$(date +%s.%N); ./bin/fill apps/$name.qnt s/$name.qnt s/$name.read; e=$?; b=$(date +%s.%N)
echo "fill exit $e in $(awk -v a=$a -v b=$b 'BEGIN{printf "%.2f",b-a}')s; read: $(cat s/$name.read 2>/dev/null)"
[ $e = 0 ] || exit $e
rm -rf st/$name
a=$(date +%s.%N); PATH=$tools timeout ${2:-560} $root/target/debug/temper-admission --bundle s/$name.qnt --store st/$name; e=$?; b=$(date +%s.%N)
echo "admission exit $e in $(awk -v a=$a -v b=$b 'BEGIN{printf "%.2f",b-a}')s"
find st/$name -name '*.verdict' | while read f; do echo "--- $f"; grep -v -E '^(tool|solver|ir-bytes|ir |served )' "$f" | cut -c1-600 | head -${3:-80}; done
