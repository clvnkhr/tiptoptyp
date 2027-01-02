"""HTTP fixtures for the test-only transport. Never allow a real account or endpoint."""

from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import json
import os
import subprocess
import threading

BINARY = Path(__file__).resolve().parents[1] / "out/ttt-fixtures"
SENSITIVE = "fixture-canary-do-not-echo"
CLOUD = "https://api.openai.com/v1"
CODE = "https://opencode.ai/inference/openai/v1"
LOCAL = "http://127.0.0.1:1234/v1"


def require_fixture(binary):
    if b"TTT_AI_FIXTURE_PORT" not in binary.read_bytes():
        raise RuntimeError("Use make fixtures and pass --binary blood/out/ttt-fixtures")


class Host(ThreadingHTTPServer):
    def __init__(self):
        super().__init__(("127.0.0.1", 0), Handler)
        self.calls = []
        self.pending = []
        self.errors = []
        self.env = {
            "TTT_AI_FIXTURE_PORT": str(self.server_port),
            "OPENAI_API_KEY": SENSITIVE,
            "OPENCODE_API_KEY": SENSITIVE,
            "LM_API_TOKEN": SENSITIVE,
        }
        self.models = ["sample/test-model"]
        self.gates = []
        self.catalog_gate = None

    def queue(self, output, delay=False, status=200, stop="stop"):
        gate = threading.Event()
        self.gates.append(gate)
        if not delay:
            gate.set()
        self.pending.append((output, gate, status, stop))
        return gate


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, response, status=200):
        raw = json.dumps(response).encode()
        self.send_response(status)
        if status == 307:
            self.send_header("Location", "/forbidden")
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        try:
            self.wfile.write(raw)
        except (BrokenPipeError, ConnectionResetError):
            pass

    def accept(self, request):
        if self.headers.get("Authorization") != "Bearer fixture-only-key":
            self.server.errors.append("Wrong fixture authorization")
        if SENSITIVE in str(request) or self.path == "/forbidden":
            self.server.errors.append("Unexpected secret or redirect")
        self.server.calls.append((self.path, request))

    def do_GET(self):
        self.accept(None)
        if self.server.catalog_gate and not self.server.catalog_gate.wait(20):
            self.server.errors.append("Test failed to release models")
        self.reply({"data": [{"id": model} for model in self.server.models]})

    def do_POST(self):
        query = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.accept(query)
        if not self.server.pending:
            self.server.errors.append("Unscheduled generation")
            self.reply({"error": "Unscheduled"}, 500)
            return
        text, gate, status, stop = self.server.pending.pop(0)
        if not gate.wait(25):
            self.server.errors.append("Test failed to release pending request")
        if status != 200:
            self.reply({"error": {"message": SENSITIVE}}, status)
        elif self.path.endswith("/responses"):
            self.reply(
                {
                    "status": "completed" if stop == "stop" else "incomplete",
                    "output": [
                        {"type": "reasoning", "text": "never show reasoning"},
                        {
                            "type": "message",
                            "role": "assistant",
                            "content": [{"type": "output_text", "text": text}],
                        },
                    ],
                }
            )
        else:
            self.reply(
                {
                    "choices": [
                        {
                            "message": {"role": "assistant", "content": text},
                            "finish_reason": stop,
                        }
                    ]
                }
            )


@contextmanager
def provider(binary):
    require_fixture(binary)
    with Host() as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            yield server
            assert not server.errors, server.errors
            assert not server.pending, "Unused provider reply"
        finally:
            for event in server.gates:
                event.set()
            server.shutdown()
            thread.join(timeout=3)


def transport():
    with provider(BINARY) as api:

        def ask(provider, address, model="gpt-5.4-mini", operation=None):
            payload = {
                "operation": operation
                or {"Generate": {"0": {"task": "Rewrite", "input": "plain text + β"}}},
                "profile": {"provider": provider, "address": address, "model": model},
            }
            result = subprocess.run(
                [BINARY, "--assistant-worker"],
                input=json.dumps(payload),
                env={**os.environ, **api.env},
                text=True,
                capture_output=True,
                timeout=8,
                check=True,
            )
            assert (
                SENSITIVE not in result.stdout + result.stderr
                and "fixture-only-key" not in result.stdout + result.stderr
            )
            return json.loads(result.stdout)

        assert ask("OpenAI", CLOUD, operation="Models") == {"Models": {"0": api.models}}
        assert api.calls[-1] == ("/api.openai.com/v1/models", None)
        # The same URL entered as a custom endpoint still has to resolve
        # publicly. The fixture uses loopback so the socket must be rejected.
        denied = ask("Compatible", CLOUD, operation="Models")
        assert "Could not reach" in denied["Failed"]["0"], denied
        assert len(api.calls) == 1
        api.models = ["gpt-test-" + str(i) for i in range(300)]
        assert ask("OpenAI", CLOUD, operation="Models") == {"Models": {"0": api.models}}
        api.models = ["sample/test-model"]
        for model, host, endpoint, path in [
            ("gpt-5.4-mini", "OpenAI", CLOUD, "/api.openai.com/v1/responses"),
            (
                "gpt-5.4-mini",
                "OpenCode",
                CODE,
                "/opencode.ai/inference/openai/v1/responses",
            ),
            (
                "kimi-k3",
                "OpenCode",
                CODE,
                "/opencode.ai/inference/openai/v1/chat/completions",
            ),
            ("", "Studio", LOCAL, "/127.0.0.1/v1/chat/completions"),
            (
                "other",
                "Compatible",
                "https://example.org/ai/v1",
                "/example.org/ai/v1/chat/completions",
            ),
        ]:
            api.queue("λ output")
            assert ask(host, endpoint, model) == {"Suggestion": {"0": "λ output"}}
            actual, req = api.calls[-1]
            assert actual == path and req["model"] == (model or api.models[0]), actual
            if path.endswith("responses"):
                assert (
                    req["store"] is False
                    and req["input"] == "plain text + β"
                    and "tools" not in req
                )
            else:
                assert (
                    req["messages"][-1] == {"role": "user", "content": "plain text + β"}
                    and not req["stream"]
                )
            if not model:
                assert api.calls[-2] == ("/127.0.0.1/v1/models", None)
        print(
            "PASS authenticated loopback exchanges for OpenAI, both OpenCode routes, LM Studio auto-detection and compatible chat"
        )
        for status in (307, 401, 429, 503):
            api.queue("", status=status)
            assert "Failed" in ask("OpenAI", CLOUD)
        api.queue("x" * (2 * 1024 * 1024))
        assert "2 MiB" in ask("OpenAI", CLOUD)["Failed"]["0"]
        api.queue("partial", stop="length")
        assert "Failed" in ask("Studio", LOCAL, "test")
        count = len(api.calls)
        for endpoint in [
            LOCAL,
            "https://attacker.example/v1",
            "https://api.openai.com.example.org/v1",
            "https://api.openai.com/v1/other",
            "http://localhost:1234/v1",
        ]:
            assert "Failed" in ask("OpenAI", endpoint)
        assert len(api.calls) == count
        api.models.append("two")
        assert "Failed" in ask("Studio", LOCAL, "")
        assert api.calls[-1][1] is None
        print(
            "PASS redirect refusal, error sanitization, partial output, provider binding and ambiguous local model choice"
        )


if __name__ == "__main__":
    transport()
