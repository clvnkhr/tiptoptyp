#!/usr/bin/python3
"""Offline GitHub CLI fixture. Never contacts a service or uses credentials."""
import json
import os
from pathlib import Path
import sys
import time

root = Path(os.environ["GH_CONFIG_DIR"]).parent
assert root == Path(sys.argv[0]).parent and (root / "fixture").is_file()
assert os.environ["GH_HOST"] == "github.com"
assert os.environ.get("GH_BROWSER") == "/usr/bin/false"
assert not (set(os.environ) & {"GH_TOKEN","GITHUB_TOKEN","GH_DEBUG","GIT_DIR","GIT_WORK_TREE"})
args = sys.argv[1:]
login = root / "login"
created = root / "created.json"
user = (root / "account").read_text().strip() if (root / "account").exists() else "demo"
identity = {"id":42 if user == "demo" else 93, "login":user,"type":"User"}
if args[:2] == ["auth","status"]:
    assert "--show-token" not in args
    print(json.dumps({"hosts":{"github.com":[{"host":"github.com","login":user,"tokenSource":"keyring",
                                             "state":"success","active":True}] if login.exists() else []}}))
elif args[:2] == ["auth","login"]:
    assert "--web" in args and "--clipboard=false" in args
    print("First copy your one-time code: AAAA-BBBB",file=sys.stderr,flush=True)
    print("https://github.com/login/device",file=sys.stderr,flush=True)
    for _ in range(200):
        if (root / "approved").exists():
            break
        time.sleep(0.05)
    else:
        sys.exit(3)
    login.touch()
    if (root / "unsafe").exists():
        (root / "profile" / "hosts.yml").write_text("oauth_token: SIMULATION\n")
elif args[:4] == ["api","--hostname","github.com","--method"]:
    method, route = args[4:6]
    if route == "user":
        assert method == "GET"
        print(json.dumps(identity))
    elif route == "user/repos":
        assert method == "POST"
        assert "auto_init=false" in args and "private=true" in args
        with (root / "posts").open("a") as log:
            print("POST",file=log)
        assert not created.exists()
        name = args[args.index("--raw-field")+1].split("=")[1]
        url = f"https://github.com/{user}/{name}"
        created.write_text(json.dumps({"id":123,"owner":identity,"private":True,"name":name,"clone_url":url+".git","html_url":url}))
        if (root / "delay").exists():
            time.sleep(20)
        print(created.read_text())
    elif method=="GET" and route.startswith("repos/"):
        with (root / "gets").open("a") as log:
            print("GET",file=log)
        if not created.exists():
            print("gh: Not Found (HTTP 404)",file=sys.stderr)
            sys.exit(1)
        print(created.read_text())
    else:
        sys.exit(4)
else:
    sys.exit(5)
