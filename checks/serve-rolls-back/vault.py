"""A vault's store on loopback, which keeps what nodes write to it, in memory, and holds every read of a sealed value
until it is told to answer. It writes a line, the time in whole seconds, to the first file as each read it holds
arrives, and answers every read, held or new, once the second file is there.

Usage: python3 -I vault.py <port> <held file> <answers file>
"""

import http.server
import os
import sys
import threading
import time

PORT, HELD, ANSWERS = sys.argv[1:]
# Where a vault keeps its sealed values under the address it is given, the one 44-serve-rolls-back gives its nodes.
VALUES = "/store/vault/"
kept, writing = {}, threading.Lock()


class Store(http.server.BaseHTTPRequestHandler):
    def answer(self, status, body=b""):
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path.startswith(VALUES) and not os.path.exists(ANSWERS):
            with open(HELD, "a", encoding="ascii") as held:
                held.write(f"{int(time.time())}\n")
            while not os.path.exists(ANSWERS):
                time.sleep(0.1)
        with writing:
            body = kept.get(self.path)
        if body is None:
            self.answer(404)
        else:
            self.answer(200, body)

    def do_PUT(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        with writing:
            there = self.headers.get("If-None-Match") == "*" and self.path in kept
            if not there:
                kept[self.path] = body
        self.answer(412 if there else 200)

    def do_DELETE(self):
        with writing:
            kept.pop(self.path, None)
        self.answer(204)

    def log_message(self, *said):
        pass


server = http.server.ThreadingHTTPServer(("127.0.0.1", int(PORT)), Store)
print("holding", flush=True)
server.serve_forever()
