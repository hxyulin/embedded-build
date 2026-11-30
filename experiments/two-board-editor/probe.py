"""Check go-to-definition for both boards in one rust-analyzer LSP session."""

import json
from pathlib import Path
from queue import Empty, Queue
import subprocess
from threading import Thread
from time import monotonic, sleep

ROOT = Path(__file__).resolve().parent


def receive(stream, inbox):
    while line := stream.readline():
        size = int(line.split(b":", 1)[1])
        while stream.readline() not in (b"\r\n", b""):
            pass
        inbox.put(json.loads(stream.read(size)))


def send(stream, method, params, request_id=None):
    message = {"jsonrpc": "2.0", "method": method, "params": params}
    if request_id is not None:
        message["id"] = request_id
    payload = json.dumps(message).encode()
    stream.write(f"Content-Length: {len(payload)}\r\n\r\n".encode() + payload)
    stream.flush()


def main():
    project = json.loads((ROOT / "rust-project.json").read_text())
    backends = {
        crate["cfg"][0]: Path(crate["env"]["OUT_DIR"]) / "chip.rs"
        for crate in project["crates"] if crate["display_name"] == "backend"
    }
    assert len(set(backends.values())) == 2, backends

    with subprocess.Popen(
        ["rust-analyzer"], cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as server:
        inbox = Queue()
        Thread(target=receive, args=(server.stdout, inbox), daemon=True).start()
        request_id = 0

        def notify(method, params):
            send(server.stdin, method, params)

        def request(method, params):
            nonlocal request_id
            request_id += 1
            send(server.stdin, method, params, request_id)
            deadline = monotonic() + 45
            while monotonic() < deadline:
                try:
                    message = inbox.get(timeout=max(0, deadline - monotonic()))
                except Empty:
                    break
                if message.get("id") == request_id and "method" not in message:
                    error = message.get("error")
                    if method == "textDocument/definition" and error and error["code"] == -32801:
                        return None
                    if error:
                        raise RuntimeError(error)
                    return message.get("result")
            raise TimeoutError(method)

        def definitions(path, token):
            source = path.read_text()
            lines = source.splitlines()
            line, = [index for index, text in enumerate(lines) if token in text]
            document = {"uri": path.as_uri()}
            notify("textDocument/didOpen", {
                "textDocument": {**document, "text": source, "languageId": "rust", "version": 1}
            })
            position = {"line": line, "character": lines[line].index(token)}
            deadline = monotonic() + 45
            while True:
                locations = request("textDocument/definition", {
                    "textDocument": document, "position": position,
                })
                if isinstance(locations, dict):
                    locations = [locations]
                uris = {item.get("targetUri", item.get("uri")) for item in locations or []}
                if uris or monotonic() >= deadline:
                    return uris
                sleep(0.25)

        try:
            info = request("initialize", {
                "processId": None,
                "rootUri": ROOT.as_uri(),
                "capabilities": {},
                "initializationOptions": {
                    "linkedProjects": [str(ROOT / "rust-project.json")],
                    "checkOnSave": False,
                },
            })
            notify("initialized", {})
            print(info.get("serverInfo", {}))
            for chip in ("a", "b"):
                path = ROOT / "boards" / f"board-{chip}" / "src" / "lib.rs"
                token = f"CHIP_{chip.upper()}_ID"
                expected = backends[f'feature="chip-{chip}"'].as_uri()
                uris = definitions(path, token)
                if uris != {expected}:
                    raise AssertionError(f"board-{chip}: expected {expected}, got {uris}")
                print(f"board-{chip} {token} resolves to {expected}")
            shared_uris = definitions(ROOT / "backend" / "src" / "lib.rs", "GENERATED_ID")
            contexts = [
                feature for feature, path in backends.items() if path.as_uri() in shared_uris
            ]
            if not contexts:
                raise AssertionError(f"shared backend gave no generated definition: {shared_uris}")
            print(f"Shared backend resolves GENERATED_ID using {', '.join(contexts)}")
            request("shutdown", None)
            notify("exit", None)
            if server.wait(timeout=10) != 0:
                raise RuntimeError("rust-analyzer did not exit cleanly")
        finally:
            if server.poll() is None:
                server.kill()


if __name__ == "__main__":
    main()
