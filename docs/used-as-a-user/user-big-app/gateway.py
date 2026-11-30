#!/usr/bin/env python3
"""A card gateway outside the app, for an app's outside call to reach: gateway.py <port> <log file>. Answers 200 unless the path asks otherwise."""
import http.server, json, sys, time

log_file = sys.argv[2]


class Gateway(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0)).decode(errors="replace")
        with open(log_file, "a") as out:
            out.write(json.dumps({"at": time.time(), "path": self.path, "key": self.headers.get("Idempotency-Key"), "body": body}) + "\n")
        said = json.dumps({"approved": True}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(said)))
        self.end_headers()
        self.wfile.write(said)

    do_GET = do_POST

    def log_message(self, *_):
        pass


http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Gateway).serve_forever()
