"""Opt-in matched memory samples for Blood UI and its private helper processes."""
import argparse
from collections import Counter
import hashlib
import json
import platform
from statistics import median
import time

from document import configure, EVIDENCE, ROOT, workspace
from footprint import fixture
from handwriting import draw, recognized, TRIANGLE
from runtime import process_footprints


def observe(pid, lane, phase):
    rows = []
    for _ in range(5):
        time.sleep(.2)
        by_role = Counter()
        for name, size in process_footprints(pid, names=True):
            by_role[name] += size
        rows.append(dict(by_role))
    helpers = sorted(set().union(*rows))
    values = {name: round(median(row.get(name, 0) for row in rows)/2**20, 1) for name in helpers}
    total = round(median(sum(row.values()) for row in rows)/2**20, 1)
    print(lane, phase, total, "MiB", values, flush=True)
    return {"phase": phase, "tree_mib": total, "roles_mib": values, "bytes": rows}


def measure(opts, kind, renderer, setting):
    opts.interactive = renderer == "Tinymist"
    source = fixture(kind)
    fx = setting == "Wake"
    profile = {"ltex": {"enabled": setting == "LTeX+"}, "english_grammar": setting == "Harper",
               "auto_save": False, "floating_status_history": False,
               "editor_effects": {"enabled": fx, "cursor_input": "Caret", "cursor_afterburner": fx,
                                  "cursor_trail": "Wake"}}
    lane = "-".join((kind, renderer, setting))
    with workspace("Costs."+kind, source, opts, profile=profile, env={"TIPTOPTYP_UI_TRACE": "0"}) as s:
        s.post("resize", 1400, 883)
        if kind != "txt":
            s.renderer(renderer)
        s.post("wait", "writing", 60000)
        writing = s.post("writing")["writing"]
        assert not writing["error"], writing["error"]
        assert writing["ltex"] == (setting == "LTeX+") and writing["harper"] == (setting == "Harper")
        if setting == "LTeX+":
            assert writing["server"] == "ready"
        time.sleep(.6)
        samples = [observe(s.app.pid, lane, "ready")]
        if kind == "typ" and setting in ("Off", "Wake"):
            # The control performs the same moves, redraws and manual clock steps.
            s.select(source.index("increasing"))
            s.post("effects", "step", 0)
            for _ in range(12):
                s.post("window", "repeat", "editor", "right")
                s.post("effects", "step", 16)
            assert ("Wake" in s.post("effects")["live_styles"]) == fx
            samples.append(observe(s.app.pid, lane, "arrows"))
            s.post("effects", "run")
            if setting == "Off":
                s.trigger("editor.handwriting")
                draw(s, TRIANGLE)
                assert recognized(s)
                samples.append(observe(s.app.pid, lane, "drawing"))
        assert s.source() == source
    return {"lane": lane, "fixture": hashlib.sha256(source.encode()).hexdigest(), "samples": samples}


if __name__ == "__main__":
    opts = configure(argparse.ArgumentParser())
    result = {"macOS": platform.mac_ver()[0], "machine": platform.machine(),
              "binary": hashlib.sha256(opts.binary.read_bytes()).hexdigest(), "runs": []}
    # Service code and launcher flags can change independently of ttt.
    services = ROOT / "blood/services"
    result["services"] = {name: hashlib.sha256((services / name).read_bytes()).hexdigest()
                          for name in ("harper.mjs", "messages.mjs", "ltex.sh", "ltex-lazy-19.0.0.jar", "package-lock.json")}
    result["services"]["mac-tools.json"] = hashlib.sha256((ROOT / "blood/mac-tools.json").read_bytes()).hexdigest()
    service_id = hashlib.sha256(json.dumps(result["services"], sort_keys=True).encode()).hexdigest()
    output = EVIDENCE / ("feature-memory-"+result["binary"][:12]+"-"+service_id[:12]+".json")
    for kind, engine, checks in (("txt", "Editor", ("Off",)), ("tex", "PDFium", ("Off", "LTeX+")),
                                 ("typ", "Tinymist", ("Off", "Wake", "LTeX+", "Harper")),
                                 ("typ", "PDFium", ("Off", "Wake"))):
        for setting in checks:
            result["runs"].append(measure(opts, kind, engine, setting))
            output.write_text(json.dumps(result, indent=2)+"\n")
