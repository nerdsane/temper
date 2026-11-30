#!/bin/bash
export PATH=$HOME/.cargo/bin:$HOME/opt/bin:$PATH UB_RUN=~/ub2/run UB_PORT=21490 UB_BPORT=21443 UB_BUCKET=ubreak2
cd ~/ub2/h
ulimit -n 20000; PYTHONUNBUFFERED=1 "$@"
