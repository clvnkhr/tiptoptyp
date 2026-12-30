"""Exercise the real bundled server and observe when its language detector initializes."""
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "services/ltex.sh"
TEXT = "This are an example. The small example is written in the English language. Another exampl"
# Keep the fixed language, auto detection and two completion lists alive in
# one JVM. Use the app's expanded heap for this deliberately mixed workload.
HEAP = "-Xms64m -Xmx1024m -XX:MinHeapFreeRatio=10 -XX:MaxHeapFreeRatio=20 -XX:+ExitOnOutOfMemoryError"


def exercise(server, directory, log):
    def send(**fields):
        payload = json.dumps(dict(jsonrpc="2.0", **fields)).encode()
        server.stdin.write(b"Content-Length: %d\r\n\r\n" % len(payload) + payload)
        server.stdin.flush()

    def request(n, method, params):
        nonlocal diagnostics
        send(method=method, id=n, params=params)
        while True:
            headers = {}
            while True:
                line = server.stdout.readline()
                assert line, f"LTeX+ stopped before replying (exit {server.wait(timeout=5)})"
                if not line.strip():
                    break
                key, value = line.decode().split(":", 1)
                headers[key.lower()] = value.strip()
            packet = json.loads(server.stdout.read(int(headers["content-length"])))
            if "method" not in packet:
                assert packet["id"] == n and "error" not in packet, packet.get("error")
                return packet["result"]
            if packet["method"] == "textDocument/publishDiagnostics":
                if packet["params"]["uri"] == uri:
                    diagnostics = [d["code"] for d in packet["params"]["diagnostics"]]
            if "id" in packet:
                assert packet["method"] in ("workspace/configuration", "ltex/workspaceSpecificConfiguration")
                values = []
                for item in packet["params"]["items"]:
                    value = {"ltex": settings}
                    for name in filter(None, item.get("section", "").split(".")):
                        value = value.get(name) if isinstance(value, dict) else None
                    values.append(value)
                send(id=packet["id"], result=values)

    def loaded():
        # This JVM flag is restricted to the isolated test server. Check initialization,
        # since resolving a Kotlin field's class alone does not construct its dictionaries.
        trace = log.read_text()
        assert "DocumentChecker" in trace and "CompletionListProvider" in trace
        return any("Initializing " in line and "SimpleLanguageIdentifier" in line for line in trace.splitlines())

    settings = dict(language="en-GB", checkFrequency="manual", completionEnabled=True)
    uri = (directory / "example.txt").as_uri()
    diagnostics = []
    initialize = dict(processId=None, rootUri=directory.as_uri(),
                      capabilities={"workspace": {"configuration": True}})
    request(1, "initialize", initialize)
    send(method="initialized", params={})
    assert not loaded(), "Language detection ran on startup"
    for i, language in enumerate(("en-GB", "auto", "en-GB")):
        settings["language"] = language
        uri = (directory / f"example-{i}.txt").as_uri()
        doc = dict(uri=uri, languageId="plaintext", version=1, text=TEXT)
        diagnostics = []
        result = request(2 + 2*i, "workspace/executeCommand", {
            "command": "_ltex.checkDocument", "arguments": [dict(uri=uri, codeLanguageId="plaintext", text=TEXT)]})
        assert result["success"] and "PLURAL_VERB_AFTER_THIS" in diagnostics, diagnostics
        assert loaded() == (i > 0), "Expected first detector use on automatic language selection"
        send(method="textDocument/didOpen", params={"textDocument": doc})
        result = request(3 + 2*i, "textDocument/completion", {
            "textDocument": {"uri": uri}, "position": {"line": 0, "character": len(TEXT)}})
        # The en-US and en-GB dictionaries contain different suffixes.
        assert any(item["label"].startswith("example") for item in result["items"]), (language, "missing completions")
        assert loaded() == (i > 0), "A fixed-language completion initialized detection"
        send(method="textDocument/didClose", params={"textDocument": {"uri": uri}})
        print("PASS", language, "diagnostics, completion and detector initialization", flush=True)
    request(8, "shutdown", None)
    send(method="exit", params={})


def check():
    with tempfile.TemporaryDirectory() as folder:
        directory = Path(folder).resolve()
        log = directory / "initialization.log"
        env = {**os.environ, "TIPTOPTYP_LTEX_HEAP": HEAP + f" -Xlog:class+init=info:file={log}"}
        with (directory / "server.log").open("w") as err, subprocess.Popen(
            ["sh", SCRIPT, "serve"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=err,
            cwd=directory, env=env, start_new_session=True,
        ) as server:
            try:
                signal.alarm(90)
                exercise(server, directory, log)
                assert server.wait(timeout=10) == 0
            finally:
                signal.alarm(0)
                if server.poll() is None:
                    server.terminate()
                    server.wait(timeout=10)


if __name__ == "__main__":
    def timeout(_signum, _frame):
        raise TimeoutError("LTeX+ did not finish the detector journey")
    signal.signal(signal.SIGALRM, timeout)
    check()
