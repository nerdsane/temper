#!/bin/bash
# bg.sh <name> <script> <args..>: run one experiment detached, its output in res/<name>.txt, its pid in res/<name>.pid
cd ~/ub2
name=$1; shift
nohup bash h/run.sh timeout ${TMO:-580} python3 "$@" > res/$name.txt 2>&1 < /dev/null &
echo $! > res/$name.pid
