"""Drive the actual Blood table workbench with the maintained source fixtures."""
import argparse
from contextlib import contextmanager
import hashlib
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from desktop import Session, ROOT, EVIDENCE, wait_for

sys.path.insert(0, str(ROOT / "scripts"))
from desktop_ui_math_grid_journeys import math_grid_fixtures
from desktop_ui_newest_journeys import arxiv_table_cases


class Tables(Session):
    def source(self):
        return self.post("source")["source"]

    def draft(self):
        return self.post("table")["table"]

    def controls(self):
        return {c["name"]: c for c in self.post("controls")["controls"]}

    def button(self, name):
        self.post("button", name)

    def open(self, at):
        start = self.source()[:at]
        self.post("select", len(start.encode("utf-16-le")) // 2, 0)
        self.post("command", "edit.edit_table")
        assert self.focused("Table workbench"), self.post("state")["chrome"]["status"]
        return self.draft()

    def replace(self, target, value):
        self.button(target)
        self.post("key", "cmd+a")
        self.post("text", value)

    def finish(self, expected=None):
        self.button("Apply" if expected is not None else "Cancel")
        assert not self.focused("Table workbench"), self.draft()["error"]
        actual = self.source()
        original = self.path.read_text()
        assert actual == (expected if expected is not None else original), (actual[:350], str(expected)[:350])
        if expected is not None and expected != original:
            self.post("key", "cmd+z")
            assert self.source() == original
            self.post("key", "cmd+shift+z")
            assert self.source() == expected
            self.post("key", "cmd+z")
            assert self.source() == original
        assert self.path.read_text() == original


@contextmanager
def workspace(path, content, opts):
    with tempfile.TemporaryDirectory(prefix="ttt table ") as folder:
        file = Path(folder).resolve() / path
        file.write_text(content)
        log = EVIDENCE / f"tables-{path}.log"
        with log.open("w") as stream:
            app = subprocess.Popen([opts.binary, "drive", opts.renderer, "--data-dir", file.parent / "prefs", file],
                                   text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stream,
                                   start_new_session=True, env={**os.environ, "TIPTOPTYP_UI_TRACE": "1"})
            try:
                s = Tables(app, file)
                assert s.source() == content
                if path in ("simple.typ", "simple.tex"):
                    backend = "Tinymist" if opts.interactive and path.endswith(".typ") else "PDFium"
                    painted = s.post("wait", "preview", 12000)["preview"]
                    assert painted["painted"] and painted["renderer"] == backend
                    print("Renderer", backend, path, flush=True)
                s.post("command", "view.code")
                yield s
                s.post("quit")
                assert app.wait(timeout=8) == 0
                assert not list(file.parent.glob("*.pdf"))
                assert file.read_text() == content
            finally:
                if app.poll() is None:
                    app.terminate()
                    app.wait(timeout=4)


def basic(opts):
    source = "#table(columns: (40%, auto), inset: 3pt,\n  table.hline(y: 0, stroke: 1pt + blue),\n  [Alpha], [Beta], [Gamma], [Delta])"
    with workspace("simple.typ", source, opts) as s:
        for apply in (False, True):
            assert s.open(0)["columns"] == 2
            s.replace("table.cell.0.0", "Changed")
            s.button("Format")
            s.button("Format")
            assert s.source() == source
            expected = "#table(\n  columns: (40%, auto),\n  inset: 3pt,\n  table.hline(y: 0, stroke: 1pt + blue),\n  [Changed],\n  [Beta],\n  [Gamma],\n  [Delta],\n)"
            s.finish(expected if apply else None)
        s.open(0)
        s.post("key", "tab")
        assert s.draft()["position"] == 1
        s.post("key", "alt+down")
        assert s.draft()["position"] == 3
        s.button("Import Markdown")
        s.post("paste", "Intro\nname | cost\n---|---\nBob | 60")
        s.button("Import")
        assert s.draft()["error"]
        s.post("key", "cmd+a")
        s.post("paste", "name | cost\n---|---\nBob | #price")
        s.button("Import")
        assert s.draft()["cells"][-1]["value"] == r"\#price"
        s.finish()
        s.post("command", "edit.new_table")
        s.button("Format")
        s.replace("table.colspan", "2")
        s.post("key", "enter")
        assert s.draft()["cells"][0]["width"] == 2
        s.button("table.cell.0.0")
        s.post("text", "New")
        assert s.source() == source
        s.finish()
    print("PASS Typst rule and track preservation, selection, Markdown, new table and spans", flush=True)
    prefix = "\\documentclass{article}\n\\begin{document}\n"
    suffix = "\n\\end{document}\n"
    env = r"\begin{tabular}[t]{lc}Alpha & Beta \\[2pt]Gamma & Delta \\\end{tabular}"
    doc = prefix + env + suffix
    with workspace("simple.tex", doc, opts) as s:
        s.open(len(prefix))
        s.replace("table.cell.0.0", "X & Y")
        assert not s.draft()["valid"] and "table.apply" not in s.controls()
        s.replace("table.cell.0.0", "Repaired")
        s.finish(doc.replace("Alpha", "Repaired"))
    env = r"\begin{tabular}{lS[table-format=2.0]}Alpha & 60\end{tabular}"
    doc = prefix + env + suffix
    with workspace("imports.tex", doc, opts) as s:
        s.open(len(prefix))
        s.replace("table.cell.0.0", "Changed")
        expected = doc.replace("\\begin{document}", "\\usepackage{siunitx}\n\\begin{document}").replace("Alpha", "Changed")
        s.finish(expected)
    print("PASS TeX cell validation, repair, imports, exact undo and redo", flush=True)


def compact(opts):
    old = "A long table cell stays inside its own row. " * 16
    new = "Edited text remains visible with the footer pinned. " * 16
    old, new = old.rstrip(), new.rstrip()
    rows = [[old, "Neighbour", "Status"]] + [[f"Row {i}", f"Owner {i}", "Planned"] for i in range(1, 36)]
    for tex in [False, True]:
        if tex:
            prefix = "\\documentclass{article}\n\\begin{document}\n"
            content = "\\begin{tabular}{lll}\n" + "".join(" & ".join(row) + "\\\\\n" for row in rows) + "\\end{tabular}"
            source = prefix + content + "\n\\end{document}\n"
        else:
            prefix = ""
            source = "#table(\n  columns: 3,\n" + "".join("  [" + cell + "],\n" for row in rows for cell in row) + ")"
        with workspace("compact.tex" if tex else "compact.typ", source, opts) as s:
            for apply in [False, True]:
                s.open(len(prefix))
                s.post("resize", 620, 420)
                sizes = [w["size"] for w in s.post("windows")["windows"]]
                assert sizes == [[620, 420], [1512, 887]]
                s.replace("table.cell.0.0", new)
                if tex:
                    s.button("table.cell.0.1")
                else:
                    s.post("key", "tab")
                s.post("key", "cmd+a")
                s.post("text", "Edited neighbour")
                controls = s.controls()
                assert controls["table.cell.2.0"]["y"] - controls["table.cell.1.0"]["y"] == 36
                s.post("wheel", 0, 260)
                assert s.draft()["scroll"] >= 250 and s.source() == source
                for target in ("table.cancel", "table.apply"):
                    assert controls[target] == s.controls()[target]
                s.finish(source.replace(old, new).replace("Neighbour", "Edited neighbour") if apply else None)
            print("PASS compact rows, independent sizing, long cells and scroll", s.path.suffix, flush=True)


def mathematics(opts):
    for fixture in math_grid_fixtures():
        source = fixture["source"]
        with workspace(fixture["filename"], source, opts) as s:
            for case in fixture["cases"]:
                at = sum(len(line) + 1 for line in source.splitlines()[:case["line"]])
                for how in case["dispositions"]:
                    draft = s.open(at)
                    values = [c["value"] for c in draft["cells"]]
                    assert draft["kind"] == case["kind"] and draft["math"]
                    assert values == sum(case["cells"], []), values
                    assert not any(c["locked"] for c in draft["cells"])
                    s.replace("table.cell.0.0", case["edited_cell"])
                    assert s.source() == source
                    s.finish(case["applied"] if how == "apply" else None)
                if case["kind"] == "mat":
                    s.open(at)
                    s.replace("table.rows", "3")
                    s.post("key", "enter")
                    assert s.draft()["rows"] == 3
                    s.finish(source.replace("  0, frac(1, 2),\n", "  0, frac(1, 2);\n  0, 0;\n"))
                print("PASS math", case["kind"], flush=True)


def arxiv(opts):
    for case in arxiv_table_cases():
        source = case["source"]
        with workspace(case["file"], source, opts) as s:
            for apply in (False, True):
                draft = s.open(source.index(case["table"]) + 1)
                assert (draft["rows"], draft["columns"]) == case["dimensions"]
                if apply and case["file"] == "platonic-metrics.tex":
                    wait_for("checkmark sample", lambda: any(c["value"] == "✓" for c in s.draft()["cells"]), 20)
                y, x = case["cell"]
                c = next(cell for cell in draft["cells"] if (cell["row"], cell["column"]) == (y, x))
                assert not c["locked"] and c["value"] == case["editor_text"], c
                s.post("cell", y, x)
                s.replace(f"table.cell.{y}.{x}", case["edited_editor_text"])
                assert s.source() == source
                s.finish(source.replace(case["edit_before"], case["edit_after"], 1) if apply else None)
            if case["file"] == "scipy-optimizers.tex":
                s.open(source.index(case["table"]))
                s.post("resize", 620, 420)
                controls = s.controls()
                assert "table.cell.1.13" not in controls
                s.post("wheel", 5000, 0)
                assert s.controls()["table.apply"] == controls["table.apply"]
                s.replace("table.cell.1.13", "1.1")
                s.finish(source.replace("0.19 & 1.0", "0.19 & 1.1", 1))
            print("PASS", case["file"], case["dimensions"], flush=True)


def packages(opts):
    path = ROOT / "tests/fixtures/tex-table-packages.tex"
    doc = path.read_text()
    with workspace(path.name, doc, opts) as s:
        matches = list(re.finditer(r"\\begin\{(?!document)([^}]+)\}", doc))
        assert len(matches) == 12
        for match in matches:
            draft = s.open(match.start())
            assert draft["kind"] == match[1] and draft["valid"], match[1]
            assert any(c["locked"] for c in draft["cells"])
            s.finish(doc)
        print("PASS all 12 TeX package layouts and no-op Apply", flush=True)


def samples(opts):
    cases = [("computed.typ", "#let price = 60\n#table(columns: 2, [Revenue], [#price])", "#table")]
    for name, package, spec in [("tabular", "", "{ll}"), ("tblr", "tabularray", "[baseline=T]{colspec={Q[l]X[2,r]},hlines,vlines}"),
                                ("tabular", "siunitx", "{lS[table-format=2.0]}")]:
        preamble = "\\documentclass{article}\n" + (f"\\usepackage{{{package}}}\n" if package else "")
        source = preamble + "\\newcommand{\\revenue}{60}\n\\begin{document}\n" + f"\\begin{{{name}}}{spec}Revenue & \\revenue\\\\\\end{{{name}}}\n\\end{{document}}\n"
        cases.append(((package or name) + ".tex", source, f"\\begin{{{name}}}"))
    for name, doc, target in cases:
        with workspace(name, doc, opts) as s:
            s.open(doc.index(target))
            s.finish()
            s.open(doc.index(target))
            wait_for("compiler sample", lambda: s.draft()["cells"][1]["value"] != "Evaluating…", 62)
            locked = s.draft()["cells"][1]
            assert locked["locked"] and locked["value"] == "60", (name, locked)
            s.button("table.locked.0.1")
            s.post("text", "must stay locked")
            s.replace("table.cell.0.0", "Income")
            expected = doc.replace("Revenue", "Income")
            if name.endswith("typ"):
                expected = "#let price = 60\n#table(\n  columns: 2,\n  [Income],\n  [#price],\n)"
            s.finish(expected)
            print("PASS sample cancellation, recovery and protected expression", name, flush=True)


if __name__ == "__main__":
    tests = {"tables": basic, "compact": compact, "math_grids": mathematics, "arxiv_tables": arxiv, "packages": packages, "samples": samples}
    ap = argparse.ArgumentParser()
    ap.add_argument("--binary", type=Path, default=ROOT / "blood/out/tiptoptyp-dev")
    ap.add_argument("--interactive", action="store_true")
    ap.add_argument("--only", choices=tests.keys(), action="append")
    opts = ap.parse_args()
    opts.binary = opts.binary.resolve()
    opts.renderer = "--partial" if opts.interactive else "--pdfium"
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    print("Build", hashlib.sha256(opts.binary.read_bytes()).hexdigest(), opts.renderer, flush=True)
    for name in opts.only or tests:
        tests[name](opts)
