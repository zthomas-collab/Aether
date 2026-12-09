#!/usr/bin/env python3
"""Loopback-only, read-only MuleNet operations dashboard."""

import argparse
from collections import deque
import getpass
from hashlib import scrypt
from hmac import compare_digest, digest
import http.client
from http.cookies import CookieError, SimpleCookie
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import secrets
from threading import Lock
from time import monotonic
from urllib.parse import parse_qs

from views import dashboard, login


ROOT = Path(__file__).resolve().parent
SESSION_AGE = 1800
LOGIN_WINDOW = 60
LOGIN_ATTEMPTS = 8
COOKIE_NAME = "mulenet_admin"
LOGIN_COOKIE = "mulenet_login"
POLICY = (
    "default-src 'none'; style-src 'self'; script-src 'self'; img-src 'self'; "
    "form-action 'self'; base-uri 'none'; frame-ancestors 'none'"
)


class AdminServer(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, port, relay_port, password):
        super().__init__(("127.0.0.1", port), Request)
        self.origin = f"http://127.0.0.1:{self.server_port}"
        self.host = f"127.0.0.1:{self.server_port}"
        self.relay_port = relay_port
        self.salt = secrets.token_bytes(16)
        self.password_hash = self.digest(password)
        self.benchmark = json.loads((ROOT / "relay-benchmark.json").read_text())
        self.sessions = {}
        self.attempts = deque()
        self.lock = Lock()

    def digest(self, password):
        return scrypt(password.encode(), salt=self.salt, n=16384, r=8, p=1)

    def can_attempt(self):
        now = monotonic()
        with self.lock:
            while self.attempts and now - self.attempts[0] >= LOGIN_WINDOW:
                self.attempts.popleft()
            if len(self.attempts) >= LOGIN_ATTEMPTS:
                return False
            self.attempts.append(now)
            return True

    def issue(self, previous):
        token = secrets.token_urlsafe(32)
        with self.lock:
            now = monotonic()
            self.sessions = {key: expiry for key, expiry in self.sessions.items() if expiry > now}
            self.sessions.pop(previous, None)
            self.sessions[token] = now + SESSION_AGE
            self.attempts.clear()
        return token

    def authorized(self, token):
        with self.lock:
            return self.sessions.get(token, 0) > monotonic()

    def revoke(self, token):
        with self.lock:
            self.sessions.pop(token, None)

    def logout_token(self, session):
        return digest(self.salt, session.encode(), "sha256").hex()

    def relay_status(self):
        if self.relay_port is None:
            return "Not connected", "Configure a local relay to enable health checks.", "neutral"
        relay = http.client.HTTPConnection("127.0.0.1", self.relay_port, timeout=1)
        try:
            relay.request("GET", "/healthz")
            if relay.getresponse().status == 204:
                return "Online", f"Health check passed on port {self.relay_port}.", "good"
        except (OSError, http.client.HTTPException):
            pass
        finally:
            relay.close()
        return "Offline", f"Health check failed on port {self.relay_port}.", "warn"


def cookie(name, value, age):
    return f"{name}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={age}"


class Request(BaseHTTPRequestHandler):
    def setup(self):
        super().setup()
        self.connection.settimeout(5)

    def log_message(self, *_):
        # Avoid recording request headers, paths, or authentication attempts.
        pass

    def reply(self, status, body="", headers=(), content_type="text/html; charset=utf-8"):
        raw = body.encode() if isinstance(body, str) else body
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(raw)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Content-Security-Policy", POLICY)
        self.send_header("Referrer-Policy", "same-origin")
        self.send_header("X-Content-Type-Options", "nosniff")
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        if raw:
            self.wfile.write(raw)

    def redirect(self, path, *cookies):
        self.reply(303, headers=[("Location", path), *(("Set-Cookie", value) for value in cookies)])

    def cookie(self, name):
        jar = SimpleCookie()
        try:
            jar.load(self.headers.get("Cookie", ""))
            return jar[name].value if name in jar else ""
        except CookieError:
            return ""

    def trusted_host(self):
        return self.headers.get_all("Host", []) == [self.server.host]

    def form(self):
        if self.headers.get("Content-Type") != "application/x-www-form-urlencoded" or self.headers.get("Transfer-Encoding"):
            return None
        try:
            lengths = self.headers.get_all("Content-Length", [])
            if len(lengths) != 1 or not lengths[0].isascii() or not lengths[0].isdigit():
                return None
            length = int(lengths[0])
            if not 1 <= length <= 2048:
                return None
            values = parse_qs(self.rfile.read(length).decode(), max_num_fields=4, strict_parsing=True)
            if any(len(value) != 1 for value in values.values()):
                return None
            return {name: value[0] for name, value in values.items()}
        except (ValueError, UnicodeError):
            return None

    def login_page(self, status=200, error=""):
        token = secrets.token_urlsafe(32)
        self.reply(status, login(token, error), [("Set-Cookie", cookie(LOGIN_COOKIE, token, 300))])

    def do_GET(self):
        if not self.trusted_host():
            self.reply(421, "Use the configured loopback address.")
            return
        asset = {
            "/style.css": ("style.css", "text/css; charset=utf-8"),
            "/dashboard.js": ("dashboard.js", "application/javascript; charset=utf-8"),
        }.get(self.path)
        if asset:
            self.reply(200, (ROOT / asset[0]).read_bytes(), content_type=asset[1])
            return
        session = self.cookie(COOKIE_NAME)
        authorized = self.server.authorized(session)
        if self.path == "/login":
            if authorized:
                self.redirect("/")
            else:
                self.login_page()
        elif self.path in ("/", "/benchmark.json") and not authorized:
            self.redirect("/login")
        elif self.path == "/":
            self.reply(200, dashboard(self.server.benchmark, self.server.relay_status(), self.server.logout_token(session)))
        elif self.path == "/benchmark.json":
            self.reply(
                200, json.dumps(self.server.benchmark, indent=2) + "\n",
                [("Content-Disposition", 'attachment; filename="mulenet-relay-benchmark.json"')],
                "application/json",
            )
        else:
            self.reply(404, "Page not found.")

    def do_POST(self):
        if not self.trusted_host() or self.headers.get("Origin") != self.server.origin:
            self.reply(403, "Form must be submitted from the local admin page.")
            return
        form = self.form()
        if form is None:
            self.reply(400, "Invalid form.")
            return
        token = form.get("csrf", "").encode()
        session = self.cookie(COOKIE_NAME)
        if self.path == "/login":
            expected = self.cookie(LOGIN_COOKIE).encode()
            if not expected or not compare_digest(token, expected):
                self.login_page(403, "The sign-in form expired. Try again.")
            elif not self.server.can_attempt():
                self.login_page(429, "Too many attempts. Try again in a minute.")
            else:
                user_matches = compare_digest(form.get("username", "").encode(), b"admin")
                password_matches = compare_digest(self.server.digest(form.get("password", "")), self.server.password_hash)
                if user_matches and password_matches:
                    issued = self.server.issue(session)
                    self.redirect("/", cookie(COOKIE_NAME, issued, SESSION_AGE), cookie(LOGIN_COOKIE, "", 0))
                else:
                    self.login_page(401, "The username or password was incorrect.")
        elif self.path == "/logout":
            if not self.server.authorized(session) or not compare_digest(token, self.server.logout_token(session).encode()):
                self.reply(403, "Invalid session.")
                return
            self.server.revoke(session)
            self.redirect("/login", cookie(COOKIE_NAME, "", 0))
        else:
            self.reply(404, "Page not found.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, default=17070)
    parser.add_argument("--relay-port", type=int)
    parser.add_argument("--password-file", type=Path, help="Read a password from an owner-only file")
    args = parser.parse_args()
    if not 1 <= args.port <= 65535 or (args.relay_port is not None and not 1 <= args.relay_port <= 65535):
        parser.error("ports must be between 1 and 65535")
    if args.password_file:
        if args.password_file.stat().st_mode & 0o077:
            parser.error("password file must only be accessible by its owner")
        password = args.password_file.read_text().rstrip("\r\n")
    else:
        password = getpass.getpass("Set the local admin password (12+ characters): ")
    if not 12 <= len(password) <= 256:
        parser.error("password must contain 12–256 characters")
    with AdminServer(args.port, args.relay_port, password) as server:
        print(f"MuleNet admin: {server.origin}", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass


if __name__ == "__main__":
    main()
