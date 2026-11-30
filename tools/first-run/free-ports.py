#!/usr/bin/env python3
"""Ports on this machine that nothing holds, for a node's listener and its messaging, or a container's published port.

Each count asked for is a run of that many consecutive ports, and the first port of each run is printed, in the order
asked, on one line. Every port of every run is below the kernel's ephemeral range (net.ipv4.ip_local_port_range, 32768
to 60999 on Linux by default), so no outgoing connection can be handed one between this choice and the bind that uses
it. Each is bound here once on every IPv4 address and let go, so no TCP socket holds it already, and no two runs of
one call share a port. A port chosen in the ephemeral range was how a node's start failed with "starting the node
(address in use)" while the background checks ran (11 November): its messaging port, the listener's plus one, was held by an
outgoing connection.

Usage: python3 -I free-ports.py [count]...  (one port if none is given). Exits 2 if no such run can be found.
"""

import random
import socket
import sys

# The lowest port handed out, clear of the well-known and registered ports most services take.
LOWEST = 10000
# How many runs are drawn before saying none is free.
DRAWS = 1000


def ephemeral_start():
    """The first port the kernel hands an outgoing connection, as it says, or Linux's default if it can't be read."""
    try:
        with open("/proc/sys/net/ipv4/ip_local_port_range", encoding="ascii") as limits:
            return int(limits.read().split()[0])
    except (OSError, ValueError, IndexError):
        return 32768


def free(port):
    """Whether this TCP port can be bound on every IPv4 address now: bound once, with no reuse asked, and let go."""
    one = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        one.bind(("0.0.0.0", port))
    except OSError:
        return False
    finally:
        one.close()
    return True


def main(counts):
    below = ephemeral_start()
    taken = set()
    firsts = []
    for count in counts:
        if count < 1 or below - count <= LOWEST:
            return 2
        for _ in range(DRAWS):
            first = random.randrange(LOWEST, below - count + 1)
            run = range(first, first + count)
            if not taken.intersection(run) and all(free(port) for port in run):
                taken.update(run)
                firsts.append(first)
                break
        else:
            return 2
    print(" ".join(str(first) for first in firsts))
    return 0


if __name__ == "__main__":
    try:
        asked = [int(count) for count in sys.argv[1:]] or [1]
    except ValueError:
        sys.exit(2)
    sys.exit(main(asked))
