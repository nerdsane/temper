#!/bin/bash
# wait.sh <name>: wait for an experiment, then show what it printed, the node's failed starts counted, not shown
cd ~/ub2
timeout 590 tail --pid=$(cat res/$1.pid) -f /dev/null
grep -v "start stopped" res/$1.txt | cut -c1-${2:-420}; echo "(failed starts: $(grep -c 'start stopped' res/$1.txt))"
