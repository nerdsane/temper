#!/usr/bin/env python3
"""Share the machine's cores among the parts of a gate that run at once.

scripts/check_fast.py creates a named pipe holding one byte per core and puts its path in GATE_JOBS.
Anything that starts work takes as many bytes as the cores it will use and gives them back when it
ends, the way `make -j` shares its job slots. Outside that driver GATE_JOBS is unset, nothing waits,
and the scripts behave as they do alone.
"""

from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import fcntl
import os
import threading

_LOCAL = threading.Lock()


def all_cores():
    """How many cores a run may take if it has the machine to itself."""
    return int(os.environ.get("GATE_CORES", os.cpu_count() or 1))


@contextmanager
def cores(count):
    """Hold this many cores while the body runs. One taker at a time collects its share, so two large
    takers cannot each hold part of what the other needs."""
    path = os.environ.get("GATE_JOBS")
    if not path or not count:
        yield
        return
    pipe = os.open(path, os.O_RDWR)
    taken = 0
    try:
        with _LOCAL:
            with open(path + ".lock", "a") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX)
                while taken < count:
                    taken += len(os.read(pipe, count - taken))
        yield
    finally:
        if taken:
            os.write(pipe, b"+" * taken)
        os.close(pipe)


def in_parallel(function, items, per_item=0):
    """Call function on each item and return the results in the order of items.

    Inside a gate the pipe decides how many run at once, and alone the items run one after another,
    as they always have. The first failure is raised, after the others have finished. Only work that
    starts no further work holds cores, so per_item is 0 for a function that takes its own.
    """
    items = list(items)
    if not os.environ.get("GATE_JOBS"):
        return [function(item) for item in items]

    def held(item):
        if not per_item:
            return function(item)
        with cores(per_item):
            return function(item)

    with ThreadPoolExecutor(max(1, len(items))) as pool:
        jobs = [pool.submit(held, item) for item in items]
    return [job.result() for job in jobs]
