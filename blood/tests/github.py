"""Only run against make fixtures. The fixture has no real provider."""
import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
from desktop import EVIDENCE, ROOT, Session, wait_for

APP = ROOT / "blood/out/ttt-fixtures"


class GithubFixture:
    def __init__(self, home):
        assert b"TTT_GITHUB_FIXTURE" in APP.read_bytes(), "make fixtures first"
        self.root = home / "local"
        self.provider = home / "provider 'test'"
        self.root.mkdir()
        self.provider.mkdir(mode=0o700)
        (self.provider / "fixture").touch()
        shutil.copy(Path(__file__).with_name("github_fixture.py"),self.provider / "gh")
        self.file = self.root / "main.typ"
        self.file.write_text("= Hello\n")
        self.env = {k:v for k,v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1", GIT_CEILING_DIRECTORIES=str(home),
                        GIT_TERMINAL_PROMPT="0", TTT_GITHUB_FIXTURE=str(self.provider), TIPTOPTYP_UI_TRACE="1")
        self.git("init","--initial-branch","main")
        self.git("config","--local","user.name","Test Person")
        self.git("config","--local","user.email","demo@example.invalid")

    def git(self,*args):
        return subprocess.check_output(["git",*args],cwd=self.root,env=self.env,timeout=6).decode().strip()

    def request(self,action="status",status=None,expected="",**fields):
        data = dict(workspace=str(self.root),action=action,active=str(self.file),**fields)
        if status:
            data.update(review=status["review"])
        reply = subprocess.run([APP,"--git-worker"],input=json.dumps(data),text=True,capture_output=True,
                               env=self.env,timeout=15,check=True)
        body = json.loads(reply.stdout)
        assert expected in body["error"] if expected else not body["error"], (action,body["error"])
        assert "SIMULATION" not in reply.stdout and "AAAA-BBBB" not in reply.stdout
        return body

    def ui(self):
        EVIDENCE.mkdir(parents=True,exist_ok=True)
        log_path = EVIDENCE / "github-ui.log"
        p=self.provider
        with log_path.open("w") as log:
            def start():
                app=subprocess.Popen([APP,"drive","--pdfium",self.file],stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                                     text=True,stderr=log,env=self.env,start_new_session=True)
                return app,Session(app,self.file)
            def cmd(name):
                session.post("command","git.github."+name)
            def state():
                return session.post("wait","github",12000)["github"]
            def create():
                cmd("create")
                assert session.focused("Create on GitHub")
                session.post("focus","name")
                session.post("key","cmd+a")
                session.post("text","demo-notes")
                session.post("button","Create on GitHub")
            app,session=start()
            try:
                assert session.post("wait","preview",12000)["preview"]["renderer"]=="PDFium"
                assert state()["state"]=="idle"
                cmd("inspect")
                assert state()["state"]=="signed_out"
                cmd("login")
                assert state()=={"state":"device"}
                cmd("cancel")
                assert state()["state"]=="idle"
                assert not (p / "login").exists()
                cmd("login")
                assert state()=={"state":"device"}
                cmd("copy")
                assert session.post("clipboard")["clipboard"]=="AAAA-BBBB"
                cmd("open")
                (p / "approved").touch()
                wait_for("fixture sign-in acknowledgement",(p / "login").exists)
                wait_for("signed in",lambda: state().get("login")=="demo")
                (p / "account").write_text("other")
                create()
                reply=state()
                assert "account changed" in reply["error"], reply
                assert not (p / "posts").exists()
                print("PASS cancel and restart sign-in, copy privately, browser suppression, reject changed account",flush=True)
                (p / "account").write_text("demo")
                cmd("inspect")
                assert state()["login"]=="demo"
                (p / "delay").touch()
                create()
                wait_for("provider created repository",(p / "created.json").exists)
                cmd("cancel")
                assert state()["state"]=="idle"
                assert self.git("remote")==""
                assert len(list((p / "receipts").iterdir()))==1
                session.post("quit")
                assert app.wait(timeout=6)==0
                app,session=start()
                assert state()["state"]=="idle"
                cmd("inspect")
                reply=state()
                assert reply["pending"]=="demo-notes",reply
                cmd("retry")
                session.post("button","Retry connection")
                reply=state()
                assert reply["state"]=="connected" and not reply["pending"], reply
                assert self.git("remote","get-url","origin")=="https://github.com/demo/demo-notes.git"
                assert self.git("branch","--list")==""
                assert (p / "posts").read_text()=="POST\n"
                assert (p / "gets").read_text().count("GET")>=2
                assert not list((p / "receipts").iterdir())
                session.post("quit")
                assert app.wait(timeout=6)==0
                assert "AAAA-BBBB" not in log_path.read_text()
                print("PASS interrupted creation, app restart, GET recovery, exact one POST, origin connected without push",flush=True)
            finally:
                if app.poll() is None:
                    os.killpg(app.pid,signal.SIGTERM)
                    app.wait(timeout=6)

    def worker(self):
        p=self.provider
        initial=self.request()
        inspected=self.request("github.inspect",initial)
        assert not inspected["hosting"]["account"]
        (p / "approved").touch()
        (p / "unsafe").touch()
        self.request("github.login",initial,"sign-in did not finish")
        assert not (p / "profile" / "hosts.yml").exists()
        (p / "unsafe").unlink()
        login=self.request("github.login",initial)
        account=login["hosting"]["account"]
        assert account=={"login":"demo","id":42}
        request=dict(account=account,name="research",restricted=True)
        (p / "account").write_text("different")
        self.request("github.create",login,"account changed",github=request)
        assert not (p / "posts").exists()
        (p / "account").write_text("demo")
        connected=self.request("github.create",login,github=request)
        assert connected["hosting"]["connected"]
        assert (p / "posts").read_text()=="POST\n"
        remote="https://github.com/demo/research.git"
        assert self.git("remote","get-url","origin")==remote
        assert self.git("config","--local","--get",f"credential.{remote}.username")=="demo"
        assert not list((p / "receipts").iterdir())
        assert self.git("branch","--list")==""
        print("PASS simulated sign-in, fallback cleanup, identity change, private empty repository and scoped connection",flush=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--ui",action="store_true")
    args=parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        fixture=GithubFixture(Path(temp).resolve())
        if args.ui:
            fixture.ui()
        else:
            fixture.worker()
