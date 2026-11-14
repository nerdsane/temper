#!/bin/bash
# What an outside client sees of a body past the limit: curl, on a file.
export PATH=$HOME/.cargo/bin:$HOME/opt/bin:$PATH
run=~/ub2/run
tok=$(cat $run/keys/ann.token)
conf=$(mktemp); chmod 600 $conf; printf 'header = "Authorization: Bearer %s"\n' "$tok" >$conf
app=$(python3 -c "import json;print(json.load(open('$run/state.json'))['ids']['tally'])")
for mb in 3 4 5 8 20 200; do
  python3 -c "
import sys
sys.stdout.write('{\"label\":\"'+'x'*($mb*1024*1024)+'\"}')" >/tmp/ub2-body.json
  echo "== $mb MB, curl with its default Expect"
  curl -sS --config $conf --max-time 120 -o /tmp/ub2-out -w 'http=%{http_code} sent=%{size_upload} t=%{time_total}\n' -H "Idempotency-Key: curl-$mb-$RANDOM" -X POST --data-binary @/tmp/ub2-body.json "http://127.0.0.1:21490/apps/$app/tdata/Tally('curlbody$mb$RANDOM')/App.open" 2>&1 | tail -2; head -c 200 /tmp/ub2-out; echo
  echo "== $mb MB, no Expect"
  curl -sS --config $conf --max-time 120 -o /tmp/ub2-out -w 'http=%{http_code} sent=%{size_upload} t=%{time_total}\n' -H 'Expect:' -H "Idempotency-Key: curl-$mb-$RANDOM" -X POST --data-binary @/tmp/ub2-body.json "http://127.0.0.1:21490/apps/$app/tdata/Tally('curlbody$mb$RANDOM')/App.open" 2>&1 | tail -2; head -c 200 /tmp/ub2-out; echo
done
rm -f $conf /tmp/ub2-body.json /tmp/ub2-out
