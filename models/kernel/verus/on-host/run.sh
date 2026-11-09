#!/usr/bin/env bash
# kernel_on_host_plants.py runs the run.sh beside it. The one that runs Verus and keeps runs.log is one folder up.
exec "$(cd "$(dirname "$0")/.." && pwd)/run.sh" "$@"
