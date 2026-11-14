#!/bin/bash
# admit5.sh <app>...: each app through the generator and the production admission on the binaries in $B (built2 by default), each timed.
cd ~/user-big-app; root=$HOME/wt/user-big-app; b=${B:-$HOME/user-big-app/built2}; o=${O:-5}
export PATH=$HOME/.cargo/bin:$PATH
tools=$HOME/opt/solvers:$(cd $root && dirname $(rustup which rustc)):$HOME/opt/verus-0.2026.10.26/verus-x86-linux:$root/target/debug:$PATH
mkdir -p s$o st$o
for name in "$@"; do
  echo "==== $name"
  a=$(date +%s.%N); $b/fill apps/$name.qnt s$o/$name.qnt s$o/$name.read; e=$?; z=$(date +%s.%N)
  echo "fill exit $e in $(awk -v a=$a -v b=$z 'BEGIN{printf "%.2f",b-a}')s; read: $(cat s$o/$name.read 2>/dev/null)"
  [ $e = 0 ] || continue
  rm -rf st$o/$name
  a=$(date +%s.%N); PATH=$tools timeout 560 $b/temper-admission --bundle s$o/$name.qnt --store st$o/$name | cut -c1-400; e=${PIPESTATUS[0]}; z=$(date +%s.%N)
  echo "admission exit $e in $(awk -v a=$a -v b=$z 'BEGIN{printf "%.2f",b-a}')s"
  find st$o/$name -name '*.verdict' | while read f; do grep -E '^(refused-at|rule|bound)' "$f" | cut -c1-500; done
done
uptime
