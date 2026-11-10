"""Plant round 3 on entity-groups-held: plants by an agent that wrote none of this model, run by ../plant-round-3/plants.py.

Each plant is an exact edit of this model's source on a scratch copy, run at each size the README lists. RESULTS-round-3.md
says what each found. Written before this model's own plants.py was read.
"""

SIZES = ["--size=default", "--size=small", "--size=long"]

PLANTS = [
    Plant("control", "check", [], "no plant: every property holds and every witness is reached at some size", SIZES),
]
