"""Minimal stand-in for a Databricks workspace.

`databricks bundle validate` looks up the current user before it checks anything, so
it needs a workspace to talk to. This answers just enough for validation to run with
no account. It never deploys anything.

Usage: python3 scripts/fake-databricks.py <port>
"""

import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args) -> None:
        pass

    def reply(self, body: dict, status: int = 200) -> None:
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self) -> None:
        if "scim/v2/Me" in self.path:
            self.reply({"id": "1", "userName": "ci@example.com", "active": True})
        elif "workspace/get-status" in self.path:
            path = parse_qs(urlparse(self.path).query).get("path", ["/"])[0]
            self.reply({"object_type": "DIRECTORY", "path": path, "object_id": 1})
        elif ".well-known" in self.path:
            self.reply({}, 404)
        else:
            self.reply({})

    def do_POST(self) -> None:
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        self.reply({})


if __name__ == "__main__":
    ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
