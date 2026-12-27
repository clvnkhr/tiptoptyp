"""Session redirects, a held binary and temporary source locks via local HTTP."""
import argparse
import threading
from pathlib import Path
from document import configure, wait_for, workspace
from overleaf import PREFS, SOURCE, form, phase, write, state
from overleaf_auth_fixture import AuthStorageFixture


class Login(AuthStorageFixture):
    """Only this disposable form submits itself, when the test releases it."""
    def __init__(self, **kwargs):
        super().__init__(**kwargs)
        self.submit = threading.Event()
        fixture = self

        class Form(self.server.RequestHandlerClass):
            def do_GET(self):
                if self.path == "/fixture/allow":
                    return self.reply(200 if fixture.submit.wait(15) else 400, b"", "text/plain")
                super().do_GET()

            def reply(self, status, content, kind):
                if self.path == "/login" and status == 200:
                    content += b"""<script>fetch('/fixture/allow').then(r => {
                        if (r.ok) document.querySelector('form button').click()
                    })</script>"""
                super().reply(status, content, kind)
        self.server.RequestHandlerClass = Form

    def __exit__(self, *args):
        self.submit.set()
        super().__exit__(*args)


def ready(s):
    reply = s.post("wait", "overleaf", 30000)["overleaf"]
    assert reply["phase"] == "Connected" and not reply["queued"], reply
    return reply


def draft(s):
    q = s.post("state")
    return (q["owner"], s.source(), q["selection"], q["pane"], q["chrome"]["preview_owner"],
            tuple(t["owner"] for t in q["chrome"]["tabs"]))


def rejected(s, take=False):
    before = draft(s)
    assert not s.post("state")["chrome"].get("rejection")
    s.post("text", "do not insert")
    assert draft(s) == before, (before, draft(s))
    assert "Read-only" in s.post("state")["chrome"]["rejection"]
    if take:
        s.snapshot("Locked Overleaf source")
    s.key("cmd+z")
    s.post("paste", "do not paste")
    assert draft(s) == before
    wait_for("temporary warning expired", lambda: not s.post("state")["chrome"]["rejection"], 5)
    assert draft(s) == before


def reconnect(s):
    form(s)
    s.button("Reconnect")


def exercise(opts):
    with Login(preview_source="= My preview\n", project_name="Ordinary 🌿 " * 16) as fixture:
        with workspace("auth.typ", "= Home\n", opts, profile=PREFS) as s:
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            assert "overleaf.status" not in s.controls()
            form(s)
            write(s, "url", fixture.url)
            s.button("overleaf.keep")
            assert not state(s)["keep"] and "overleaf.choose" not in s.controls()
            s.button("Connect")
            assert fixture.asset_requested.wait(10)
            first = phase(s, "Downloading")
            assert first["remaining"] and not first["persistent"]
            root = Path(s.post("state")["chrome"]["root"])
            assert root.is_absolute()
            wait_for("downloaded source", lambda: s.focused("main.txt"), 4)
            assert s.source() == SOURCE
            s.select(4, 5)
            dot = s.controls()["overleaf.status"]
            before = draft(s)
            assert "Downloading" in s.post("hover", dot["x"], dot["y"])["hint"]
            assert not s.post("hover", 2, 2)["hint"] and before == draft(s)
            rejected(s, opts.capture)
            fixture.release_assets.set()
            ready(s)
            assert dot["x"] == s.controls()["overleaf.status"]["x"]
            assert "Connected" in s.post("hover", dot["x"], dot["y"])["hint"]
            assert not s.post("hover", 2, 2)["hint"]
            s.post("open", str(root / "preview.typ"))
            s.renderer("Tinymist" if opts.interactive else "PDFium")
            s.trigger("tabs.use_for_preview")
            s.post("open", str(root / "main.txt"))
            s.replace("Unsaved local 🍊\n")
            s.select(3, 6)
            keep = draft(s)
            initial = fixture.auth_observation()
            fixture.enable_auth()
            fixture.release_assets.clear()
            fixture.asset_requested.clear()
            reconnect(s)
            login = phase(s, "Sign in")
            assert draft(s) == keep and fixture.auth_observation()["login_requests"] == 1
            rejected(s)
            s.key("cmd+s")
            assert fixture.save_count == 0 and (root / "main.txt").read_text() == SOURCE
            fixture.submit.set()
            assert fixture.asset_requested.wait(10), fixture.auth_observation()
            download = phase(s, "Downloading")
            assert download["generation"] > login["generation"] and draft(s) == keep
            rejected(s)
            fixture.release_assets.set()
            ready(s)
            assert draft(s) == keep and fixture.save_count == 0
            counts = fixture.auth_observation()
            for key in ("signins", "dashboard_requests", "authenticated_project_requests",
                        "authenticated_assets", "authenticated_documents"):
                assert counts[key] - initial[key] == 1, (key, initial, counts)
            reconnect(s)
            again = ready(s)
            assert again["generation"] > download["generation"]
            assert fixture.auth_observation()["login_requests"] == 1 and draft(s) == keep
            fixture.submit.clear()
            fixture.expire_session()
            reconnect(s)
            phase(s, "Sign in")
            assert fixture.auth_observation()["login_requests"] == 2 and draft(s) == keep
            fixture.submit.set()
            wait_for("signed in again", lambda: state(s)["phase"] == "Connected")
            assert draft(s) == keep and fixture.auth_observation()["signins"] == 2
            s.replace(SOURCE)
            assert not s.post("state")["chrome"]["tabs"][0]["dirty"]
            form(s)
            s.button("Disconnect")
            phase(s, "Offline")
            rejected(s)
            s.post("open", str(s.path.parent))
            wait_for("temporary copy removed", lambda: not root.exists())
            assert s.focused("auth.typ") and s.source() == s.path.read_text()
            assert not s.post("overleaf")["linked"] and "overleaf.status" not in s.controls()
            print("PASS held asset, temporary editing guard, sign-in form, dashboard return, session reuse, expiry, dirty selection, cleanup")


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
