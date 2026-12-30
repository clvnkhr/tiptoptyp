"""Opt-in PDFium memory probe. Keep viewport capture separate from footprint samples."""
import argparse
import hashlib
import json
import platform
from statistics import median
import subprocess
import time

from document import ROOT, EVIDENCE, configure, wait_for, workspace
from runtime import process_footprints

PROFILE = {"ltex": {"enabled": False}, "english_grammar": False, "auto_save": False,
           "floating_status_history": False, "interface_theme": "Light", "document_theme": "Light",
           "comfy_text": False, "comfy_background": False}


def manuscript():
    paragraph = ("A regular solution follows from the assumptions for the initial data. "
                 "Control the boundary term by the maximum principle.\n\n"
                 "$ K_t(x) = 1 / sqrt(4 pi t) exp(-x^2 / (4 t)), quad "
                 "u(t,x) = integral_0^infinity K_t(x-y) f(y) dif y $\n\n")
    source = '#set page(paper:"a4", margin: 28mm)\n#set heading(numbering: "1.")\n'
    source += "\n#pagebreak()\n".join(
        f"= Diffusion {n} <sec{n}>\n\nConsider the estimate in @sec{1+n%100}.\n\n" + paragraph * 5
        for n in range(1, 101))
    cpu = "aarch64" if platform.machine() == "arm64" else "x86_64"
    typst = ROOT / "toolchain/bin" / f"typst-{cpu}-apple-darwin"
    pdf = subprocess.check_output([typst, "compile", "--creation-timestamp", "1704067200", "--format", "pdf", "-", "-"],
                                  input=source.encode(), timeout=30)
    assert pdf.startswith(b"%PDF-")
    return pdf


def measure(opts, pdf):
    with workspace("Notes.txt", "A short manuscript.\n", opts, files={"Lab.pdf": pdf}, profile=PROFILE,
                   env={"TIPTOPTYP_UI_TRACE": "0"}) as s:
        def sample(phase, page=None, zoom=1.0, after=.25):
            def ready():
                g = s.post("geometry", "asset")
                return (g["page"] == page and abs(g["zoom"] - zoom) < .001 and g["ready"]
                        and g["presented"] and not g["settling"] and not g["requests_pending"])

            row = {"phase": phase}
            if page:
                wait_for("settled " + phase, ready, 14)
                g = s.post("geometry", "asset")
                row.update({k: g[k] for k in ("page", "width", "height", "scale", "cached", "zoom", "admissions")})
            time.sleep(after)
            values = []
            for _ in range(5):
                values.append(dict(process_footprints(s.app.pid, names=True))["editor"])
                time.sleep(.06)
            row.update(bytes=values, mib=round(median(values) / 2**20, 2))
            print(phase, row["mib"], "MiB", flush=True)
            return row

        s.post("resize", 1400, 883)
        rows = [sample("text", after=.38)]
        s.post("open", str(s.path.with_name("Lab.pdf")))
        s.renderer("PDFium")
        rows.append(sample("first", 1))
        s.post("focus", "asset")
        assert s.post("state")["preview"]["count"] == 100
        s.key("end")
        rows.append(sample("last", 100))
        for step in (1, 2):
            s.key("cmd+alt+plus")
            rows.append(sample("zoom" + str(step), 100, 1.15**step))
        s.key("cmd+alt+0")
        rows.append(sample("fit", 100))
        s.key("cmd+w")
        wait_for("return to text", lambda: s.focused("Notes.txt"))
        rows.append(sample("closed", after=.68))
        return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, choices=range(1, 21), default=3)
    opts = configure(parser)
    pdf = manuscript()
    result = {"macOS": platform.mac_ver()[0], "machine": platform.machine(),
              "binary": hashlib.sha256(opts.binary.read_bytes()).hexdigest(),
              "pdf": hashlib.sha256(pdf).hexdigest(), "runs": []}
    for _ in range(opts.runs):
        result["runs"].append(measure(opts, pdf))
    output = EVIDENCE / ("preview-memory-" + result["binary"][:12] + ".json")
    output.write_text(json.dumps(result, indent=2) + "\n")
    print(output)
