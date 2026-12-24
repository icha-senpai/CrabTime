"""Loopback-only CrabTime browser schema publisher. See docs/browser-schema.md."""
import argparse
import hmac
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import socket
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.error import HTTPError
from urllib.request import ProxyHandler, Request, build_opener

from schema_lab_codegen import check, identifier, migration_code, module, table_from, table_code

ROOT = Path(__file__).resolve().parents[1]
DATABASE = "crabtime-browser-schema"
WEB_FILES = {
    "/": ("index.html", "text/html"),
    "/crabtime.js": ("crabtime.js", "text/javascript"),
    "/crabtime_bg.wasm": ("crabtime_bg.wasm", "application/wasm"),
    "/license.txt": ("license.txt", "text/plain"),
}
EDITOR_FILES = {
    "/schema/": ("schema.html", "text/html"),
    "/schema/editor.js": ("schema.js", "text/javascript"),
    "/schema/editor.css": ("schema.css", "text/css"),
}
LOCK = threading.Lock()
LOCAL_HTTP = build_opener(ProxyHandler({}))


def run(args, env=None):
    result = subprocess.run(args, cwd=ROOT, env=env, capture_output=True, text=True,
                            encoding="utf-8", errors="replace", timeout=600)
    if result.returncode:
        raise ValueError((result.stderr + "\n" + result.stdout).strip()[-6000:])
    return result.stdout


def api(url, body, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    try:
        with LOCAL_HTTP.open(Request(url, json.dumps(body).encode(), headers), timeout=15) as response:
            content = response.read()
            return json.loads(content) if content else None
    except HTTPError as error:
        raise ValueError(error.read(2048).decode(errors="replace")) from None


class Publisher:
    def __init__(self, directory, binaries, db_port, web_port, bindgen):
        self.directory = directory
        self.uri = f"http://127.0.0.1:{db_port}"
        self.origin = f"http://127.0.0.1:{web_port}"
        self.cli = binaries / "spacetimedb-cli.exe"
        self.config = directory / "owner.toml"
        self.web = directory / "web"
        self.web.mkdir()
        self.bindgen = bindgen
        self.tables = []
        self.pending = None
        self.access = secrets.token_urlsafe(24)
        self.cookie = secrets.token_urlsafe(32)
        self.env = {**os.environ, "CRABTIME_SPACETIME_URI": self.uri,
                    "CRABTIME_DATABASE": DATABASE, "CARGO_TERM_COLOR": "never",
                    "CARGO_TERM_PROGRESS_WHEN": "never"}

    def start(self):
        owner = api(f"{self.uri}/v1/identity", [])
        self.admin = api(f"{self.uri}/v1/identity", [])
        # The owner lives only in a temporary CLI configuration. The browser
        # can opt into a distinct layout-admin session that cannot deploy.
        run([self.cli, "--config-path", self.config, "login", "--token", owner["token"]])
        self.env["CRABTIME_LAB_ADMIN"] = self.admin["identity"]
        self.env["CRABTIME_LAB_OPERATORS"] = ""
        self.publish(self.compile(module([])), False)
        args = ["--locked", "--release", "--target", "wasm32-unknown-unknown"]
        run(["cargo", "build", "-p", "crabtime-web", *args, "--target-dir", ROOT / "target"],
            self.env)
        run([self.bindgen, "--target", "web", "--no-typescript", "--out-dir", self.web,
             "--out-name", "crabtime",
             ROOT / "target/wasm32-unknown-unknown/release/crabtime_web.wasm"])
        html = (ROOT / "apps/web/index.html").read_text(encoding="utf-8")
        marker = '<meta name="crabtime-schema-editor" content="enabled">'
        (self.web / "index.html").write_text(html.replace("<head>", f"<head>\n  {marker}", 1),
                                             encoding="utf-8")
        shutil.copy(ROOT / "assets/fonts/license.txt", self.web)

    def compile(self, source):
        rust = self.directory / "authored.rs"
        rust.write_text(source, encoding="utf-8")
        target = self.directory / "build"
        env = {**self.env, "CRABTIME_SCHEMA_RS": str(rust)}
        run(["cargo", "build", "--locked", "--release", "-p", "crabtime-server",
             "--target", "wasm32-unknown-unknown", "--no-default-features", "--features",
             "browser-schema", "--target-dir", target], env)
        return target / "wasm32-unknown-unknown/release/crabtime_server.wasm"

    def command(self, command, *args):
        return run([self.cli, "--config-path", self.config, *command.split(), DATABASE,
                    "--server", self.uri, "--no-config", *args], self.env)

    def publish(self, artifact, migration):
        flags = "--yes=skip-login,migrate,break-clients" if migration else "--yes=skip-login"
        self.command("publish", "--bin-path", artifact, "--delete-data=never", flags)

    def review(self, body):
        self.pending = None
        tables = self.tables.copy()
        migration = False
        if body.get("mode") == "create":
            check(len(tables) < 8, "The disposable publisher supports up to eight tables.")
            table = table_from(body.get("table"), 100 + len(tables))
            check(all(existing["name"] != table["name"] for existing in tables), "Table already exists.")
            tables.append(table)
            summary = f"Create private native table studio_{table['name']} and expose its Lab view."
            source = module(tables)
            artifact = self.compile(source)
            review_rust = table_code(table)[0]
            migration_rust = ""
        elif body.get("mode") == "widen":
            index, old = self.find(body)
            field = identifier(body.get("field"))
            check(any(f["name"] == field and f["type"] == "u32" for f in old["fields"]),
                  "Only an existing u32 field can be widened.")
            table = {**old, "fields": [
                {**f, "type": "u64"} if f["name"] == field else f for f in old["fields"]
            ]}
            tables[index] = table
            candidate = self.compile(module(tables))
            generated = self.directory / "generated.rs"
            self.command("migrate generate", "--bin-path", candidate, "--module-path",
                         ROOT / "server", "--out", generated, "--yes")
            migration_rust = migration_code(generated.read_text(encoding="utf-8"), table, field)
            source = module(tables, migration_rust)
            artifact = self.compile(source)
            migration = True
            summary = (f"Widen studio_{table['name']}.field_{field} from u32 to u64. "
                       "Copy all rows; open clients will reconnect.")
            review_rust = table_code(table)[0]
        else:
            raise ValueError("Unknown schema operation.")
        # Pin immutable bytes, not a reusable pathname that can be replaced
        # by a later build or a failed review.
        reviewed = artifact.read_bytes()
        check(bool(reviewed), "The compiled module is empty.")
        plan = secrets.token_urlsafe(20)
        self.pending = (plan, tables, reviewed, migration, table["name"])
        return {"plan": plan, "summary": summary, "rust": review_rust, "migration": migration_rust}

    def apply(self, body):
        check(self.pending and self.pending[0] == body.get("plan"),
              "That review is no longer current. Generate a new review.")
        plan, tables, reviewed, migration, name = self.pending
        # One-shot plan; a failed or uncertain publication requires re-review.
        self.pending = None
        artifact = self.directory / f"approved-{plan}.wasm"
        with artifact.open("xb") as output:
            output.write(reviewed)
        check(artifact.read_bytes() == reviewed, "The approved artifact changed.")
        self.publish(artifact, migration)
        self.tables = tables
        return {"tables": self.tables, "name": name}

    def discard(self, body):
        if self.pending and self.pending[0] == body.get("plan"):
            self.pending = None
        return {}

    def find(self, body):
        name = identifier(body.get("name"))
        for index, table in enumerate(self.tables):
            if table["name"] == name:
                return index, table
        raise ValueError("Select an installed table.")

    def add(self, body):
        _, table = self.find(body)
        values = body.get("values")
        check(isinstance(values, list) and len(values) == len(table["fields"]), "Supply every field.")
        arguments = []
        for value, field in zip(values, table["fields"]):
            kind = field["type"]
            if kind == "text":
                check(isinstance(value, str) and len(value.encode()) <= 512, "Text is limited to 512 bytes.")
            elif kind == "bool":
                check(type(value) is bool, "Choose a boolean value.")
            else:
                limit = (1 << int(kind[1:])) - 1
                check(isinstance(value, str) and re.fullmatch(r"[0-9]{1,20}", value)
                      and int(value) <= limit, f"{field['name']} is outside the {kind} range.")
                value = int(value)
            arguments.append(value)
        api(f"{self.uri}/v1/database/{DATABASE}/call/studio_add_{table['name']}",
            arguments, self.admin["token"])
        return {"message": "Row committed to the native table."}


def handler(publisher):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def send(self, status, content, data, cookie=None, editor=False):
            self.send_response(status)
            self.send_header("Content-Type", content)
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Referrer-Policy", "no-referrer")
            self.send_header("X-Frame-Options", "DENY")
            if editor:
                self.send_header("Content-Security-Policy",
                                 "default-src 'self'; base-uri 'none'; frame-ancestors 'none'")
            if cookie:
                self.send_header("Set-Cookie", cookie)
            self.end_headers()
            self.wfile.write(data)

        def json(self, status, body, cookie=None):
            self.send(status, "application/json", json.dumps(body).encode(), cookie)

        def host_ok(self):
            return self.headers.get("Host") == publisher.origin.removeprefix("http://")

        def authenticated(self):
            cookie = "crabtime_schema=" + publisher.cookie
            return any(hmac.compare_digest(value.strip().encode(), cookie.encode())
                       for value in self.headers.get("Cookie", "").split(";"))

        def do_GET(self):
            if not self.host_ok():
                return self.json(403, {"error": "Use the printed loopback URL."})
            path = self.path.split("?", 1)[0]
            if path in WEB_FILES:
                file, content = WEB_FILES[path]
                return self.send(200, content, (publisher.web / file).read_bytes())
            if path in EDITOR_FILES:
                file, content = EDITOR_FILES[path]
                return self.send(200, content, (ROOT / "apps/web" / file).read_bytes(), editor=True)
            if path == "/schema-api/state":
                if not self.authenticated():
                    return self.json(401, {"error": "Unlock the publisher with its terminal code."})
                with LOCK:
                    return self.json(200, {"tables": publisher.tables, "database": DATABASE})
            return self.json(404, {"error": "Not found."})

        def do_POST(self):
            if not self.host_ok() or self.headers.get("Origin") != publisher.origin:
                return self.json(403, {"error": "Same-origin browser required."})
            try:
                check(self.headers.get_content_type() == "application/json", "Expected JSON.")
                length = int(self.headers.get("Content-Length", "0"))
                check(0 < length <= 16_384, "Request exceeds the size limit.")
                self.connection.settimeout(10)
                body = json.loads(self.rfile.read(length))
                check(isinstance(body, dict), "Expected a JSON object.")
                route = self.path.removeprefix("/schema-api/")
                if route == "unlock":
                    code = body.get("code")
                    if not isinstance(code, str) or not hmac.compare_digest(code.encode(), publisher.access.encode()):
                        return self.json(401, {"error": "Incorrect publisher code."})
                    return self.json(200, {}, f"crabtime_schema={publisher.cookie}; Path=/schema-api/; HttpOnly; SameSite=Strict")
                if not self.authenticated():
                    return self.json(401, {"error": "Unlock the publisher first."})
                if route == "builder-session":
                    return self.json(200, {"key": f"crabtime:v1:{publisher.uri}/{DATABASE}",
                                           "token": publisher.admin["token"]})
                operation = {"review": publisher.review, "apply": publisher.apply, "discard": publisher.discard,
                             "add": publisher.add}.get(route)
                if operation is None:
                    return self.json(404, {"error": "Not found."})
                with LOCK:
                    result = operation(body)
                return self.json(200, result)
            except (ValueError, OSError, subprocess.TimeoutExpired) as error:
                return self.json(400, {"error": str(error)})

    return Handler


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db-port", type=int, default=49410)
    parser.add_argument("--web-port", type=int, default=49411)
    parser.add_argument("--bin-dir", type=Path, default=Path(os.environ.get("LOCALAPPDATA", ".")) /
                        "SpacetimeDB/bin/2.19.0")
    parser.add_argument("--wasm-bindgen", default="wasm-bindgen")
    args = parser.parse_args()
    check(args.db_port != args.web_port, "Choose two different ports.")
    for port in (args.db_port, args.web_port):
        check(1024 <= port <= 65535, "Choose unprivileged loopback ports.")
    with tempfile.TemporaryDirectory(prefix="crabtime-schema-") as scratch:
        directory = Path(scratch)
        publisher = Publisher(directory, args.bin_dir.resolve(), args.db_port,
                              args.web_port, args.wasm_bindgen)
        with socket.socket() as probe:
            if os.name == "nt":
                probe.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
            probe.bind(("127.0.0.1", args.db_port))  # Refuse an existing server.
        with ThreadingHTTPServer(("127.0.0.1", args.web_port), handler(publisher)) as web:
            with (directory / "server.log").open("wb") as log:
                server = subprocess.Popen(
                    [args.bin_dir.resolve() / "spacetimedb-standalone.exe", "start", "--listen-addr",
                     f"127.0.0.1:{args.db_port}", "--in-memory", "--data-dir", directory / "db",
                     "--jwt-pub-key-path", directory / "jwt.pub", "--jwt-priv-key-path",
                     directory / "jwt.key", "--non-interactive"], stdout=log, stderr=subprocess.STDOUT
                )
                try:
                    for _ in range(100):
                        check(server.poll() is None, "Disposable database could not start.")
                        try:
                            with socket.create_connection(("127.0.0.1", args.db_port), timeout=0.2):
                                break
                        except OSError:
                            time.sleep(0.1)
                    else:
                        raise ValueError("Disposable database did not start listening.")
                    print("Building disposable schema publisher and browser client…", flush=True)
                    publisher.start()
                    print(f"Open {publisher.origin}/#/lab · Publisher code: {publisher.access}", flush=True)
                    web.serve_forever()
                except KeyboardInterrupt:
                    pass
                finally:
                    server.terminate()
                    server.wait(timeout=10)


if __name__ == "__main__":
    main()
