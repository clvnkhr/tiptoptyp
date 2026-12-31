"""Isolated named documents for the CLI's offscreen Blood UI journeys."""

from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile

from desktop import Session, ROOT, EVIDENCE, wait_for


def status_anchor(report, pct=100):
    lane = report["lane"]
    rows = report["floating"]
    assert rows and all(row["bounds"][0] == lane[0] for row in rows), report
    _, top, _, height = rows[0]["bounds"]
    assert abs(lane[1] - top - height - 4*pct/100) < .1, report
    return lane[0], lane[1]


class Document(Session):
    def source(self):
        return self.post("source")["source"]

    def selection(self):
        return self.post("state")["selection"]

    def select(self, pos, length=0):
        self.post("select", pos, length)

    def key(self, code, flags=""):
        if flags:
            super().key(code, flags)
        else:
            self.post("key", code)

    def button(self, name):
        self.post("button", name)

    def trigger(self, name):
        self.post("command", name)

    def controls(self):
        return {c["name"]: c for c in self.post("controls")["controls"]}

    def replace(self, text):
        self.key("cmd+a")
        if text:
            self.post("paste", text)
        else:
            self.key("backspace")
        assert self.source() == text

    def snapshot(self, label):
        path = Path(self.post("snapshot")["path"])
        assert path.read_bytes().startswith(b"\x89PNG")
        print("Capture", label, path, flush=True)

    def renderer(self, name):
        painted = self.post("wait", "preview", 30000)["preview"]
        assert painted["painted"] and painted["renderer"] == name, painted
        print("Renderer", name, self.path.name, flush=True)

    def restore(self):
        content = self.path.read_text()
        if self.source() != content:
            self.replace(content)
        assert self.source() == content


def configure(parser):
    parser.add_argument("--binary", type=Path, default=ROOT / "blood/out/tiptoptyp-dev")
    parser.add_argument("--interactive", action="store_true")
    parser.add_argument("--capture", action="store_true")
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    EVIDENCE.mkdir(exist_ok=True, parents=True)
    print("Build", hashlib.sha256(args.binary.read_bytes()).hexdigest(), flush=True)
    return args


@contextmanager
def workspace(path, content, opts, files=None, profile=None, extra=(), session=Document, env=None, *, symlinks=None):
    with tempfile.TemporaryDirectory(prefix="ttt editor ") as folder:
        root = Path(folder).resolve()
        file = root / path
        for name, value in {path: content, **(files or {})}.items():
            dest = root / name
            dest.parent.mkdir(exist_ok=True, parents=True)
            if isinstance(value, bytes):
                dest.write_bytes(value)
            else:
                dest.write_text(value)
        for alias, target in (symlinks or {}).items():
            (root / alias).symlink_to(target)
        if profile:
            import json
            (root / "prefs").mkdir(exist_ok=True)
            (root / "prefs/app.ron").write_text(json.dumps({"tiptoptyp.settings.v1": json.dumps(profile)}))
        with opened(file, opts, root, extra, session, env) as app:
            assert app.source() == content
            yield app


@contextmanager
def opened(file, opts, root, extra=(), session=Document, env=None, *, initial_menu=None, restore=False):
    """Start a fresh process without changing a fixture or its saved state."""
    log = EVIDENCE / f"journey-{file.name}.log"
    with log.open("w") as stream:
        renderer = "--partial" if opts.interactive else "--pdfium"
        app = subprocess.Popen([opts.binary, "drive", renderer, "--data-dir", root / "prefs", *extra, *([] if restore else [file])],
                               text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stream,
                               start_new_session=True, env={**os.environ, "TIPTOPTYP_UI_TRACE": "1",
                                                           "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
                                                           **(env or {})})
        try:
            s = session(app, file)
            if initial_menu:
                wait_for("Blood UI import menu", lambda: s.menu_open(initial_menu))
            elif file.is_dir():
                wait_for("Blood UI workspace", lambda: s.focused("tiptoptyp") and Path(s.post("state")["chrome"]["root"]).resolve() == file.resolve())
            else:
                wait_for("Blood UI source window", lambda: s.focused(file.name))
            yield s
            s.post("quit")
            assert app.wait(timeout=8) == 0
            browser = root / "prefs/overleaf-browser"
            if browser.is_dir():
                assert not any(os.path.lexists(p / "SingletonLock") for p in browser.iterdir()), "Browser retained a private profile lock on exit"
        finally:
            if app.poll() is None:
                # A failed assertion can leave a dialog and a project worker
                # open. EOF takes the same bounded teardown path as drive exit.
                try:
                    app.stdin.close()
                    app.wait(timeout=8)
                except (BrokenPipeError, subprocess.TimeoutExpired):
                    app.terminate()
                    app.wait(timeout=5)
            if app.returncode != 0:
                print("See", log, flush=True)
