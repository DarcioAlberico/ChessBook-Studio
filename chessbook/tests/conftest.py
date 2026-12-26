"""A translation service on this machine, for the tests that need a network."""

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from sigil_chess.core import translation_service


@pytest.fixture
def replies(monkeypatch):
    """``replies(*answers)`` starts a server that gives them in order.

    An answer is a JSON value, raw ``bytes``, a status or ``(status, headers)``,
    or ``"cut"`` for a connection that breaks in the middle. Every service is
    looked for there; ``.requests`` has the ``(path, headers, body)`` of each
    request made, and ``.url`` the address.
    """
    servers = []

    def start(*answers):
        server = ThreadingHTTPServer(("127.0.0.1", 0), _Handler)
        server.answers = list(answers)
        server.requests = []
        server.url = f"http://127.0.0.1:{server.server_port}"
        monkeypatch.setattr(translation_service, "_service_url", lambda _name, _key: server.url)
        threading.Thread(target=server.serve_forever, args=(0.01,), daemon=True).start()
        servers.append(server)
        return server

    yield start
    for server in servers:
        server.shutdown()
        server.server_close()


class _Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        self._answer(self.rfile.read(int(self.headers["Content-Length"])))

    def do_GET(self):
        self._answer(b"")

    def _answer(self, body):
        self.server.requests.append((self.path, self.headers, body))
        answer = self.server.answers.pop(0)
        status, headers = 200, {}
        if isinstance(answer, int):
            status, answer = answer, b""
        elif isinstance(answer, tuple):
            (status, headers), answer = answer, b""
        is_cut = answer == "cut"
        if not isinstance(answer, bytes):
            answer = json.dumps(answer).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(answer) + is_cut))
        for name, value in headers.items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(answer)

    def log_message(self, *_args):
        pass
