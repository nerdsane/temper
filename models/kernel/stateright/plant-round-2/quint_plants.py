#!/usr/bin/env -S python3 -I
"""The Quint models' plants, under TLC: plants/quint.py holds them and its own runner (`run_plants`), since a plant
there is an edit to a compiled module, not a Cargo build. plants.py, as landed, runs only the Stateright models, and a
change to it waits for Sesh (run/LANDING.md, rule 7), so this file hands plants/quint.py's plants to that runner.

    quint_plants.py [plant name ...]

Run it on a workspace, as plants.py says; the output goes where plants.py's does.
"""
import importlib.util
import socket
import re
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("plants", HERE / "plants.py")
plants = importlib.util.module_from_spec(spec)
spec.loader.exec_module(plants)

if not re.match(r"(workspace-)?temper-v2-\d+$", socket.gethostname()) and not os.environ.get("PLANT_ANYWHERE"):
    raise SystemExit(f"quint_plants.py: {socket.gethostname()} is not a workspace; run it on one")
module = plants.load("quint")
wanted = sys.argv[1:]
chosen = [p for p in module.PLANTS if not wanted or p.name in wanted]
out_dir = plants.STATE / "out" / "quint"
out_dir.mkdir(parents=True, exist_ok=True)
module.run_plants(chosen, out_dir)
