"""Real TexLab and Badness, using only the Blood UI command channel."""
import argparse
from document import workspace, configure, wait_for

START = "\\documentclass{article}\n\\begin{document}\n"
END = "\\end{document}\n"
DOC = START + (
    "$x^{2}$\n% diag: off\n\\ref{invisible}\n% diag: on\n"
    "\\ref{missing-fixture-label}\n\\[\n    x^2\n\n    y\n\\]\n"
) + END


def problems(opts):
    with workspace("issues.tex", DOC, opts, profile={"tex": {"build_enabled": False}}) as s:
        s.trigger("view.problems")

        def issues():
            return s.post("problems")["issues"]

        wait_for("both real TeX providers", lambda: len({f["group"].split(" · ")[1] for f in issues()}) == 2)
        rows = issues()
        assert len(rows) == 3 and not any("invisible" in r["label"] for r in rows), rows
        assert {r["detail"] for r in rows} == {"issues.tex:7", "issues.tex:10"}, rows
        paragraph = next(i for i, r in enumerate(rows) if "Blank line" in r["label"])
        reference = next(i for i, r in enumerate(rows) if "missing-fixture-label" in r["label"])
        s.button(f"problem.{paragraph}")
        assert s.selection() == [DOC.index("\n\n") + 1, 0], s.selection()
        s.button(f"problem.{reference}")
        assert s.selection() == [DOC.index("\\ref{missing"), len("\\ref{missing-fixture-label}")], s.selection()
        if opts.capture:
            s.snapshot("Problems")
        s.replace(START + "Valid text.\n" + END)
        wait_for("fresh empty diagnostics", lambda: len(issues()) == 0)
        s.replace(START + "".join(f"\\ref{{miss{i}}}\n" for i in range(36)) + END)
        wait_for("long panel", lambda: len(issues()) >= 36)
        row = s.controls()["problem.0"]
        s.post("wheel", 0, 400, row["x"], row["y"])
        wait_for("Problems scroll", lambda: "problem.0" not in s.controls())
        name = next(k for k in s.controls() if k.startswith("problem."))
        s.button(name)
        assert s.selection()[1] > 0
        s.restore()
    print("PASS TeX filters, display math explanation, Problems jumps, refresh and scrolling", flush=True)


if __name__ == "__main__":
    tests = dict(problems=problems)
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", action="append", choices=tests)
    args = configure(ap)
    for name in args.only or tests:
        tests[name](args)
