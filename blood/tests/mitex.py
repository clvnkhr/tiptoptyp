"""Round-trip generated Typst via the hidden Blood UI, Tinymist and PDFium."""
import argparse
import time

from document import configure, wait_for, workspace

IMPORT = '#import "@preview/mitex:0.2.7": mi\n'
ALL = '#import "@preview/mitex:0.2.7": mi, mitex\n'
BUTTON = "editor.toggle_tex_mode"


def mode(s):
    return s.post("mitex")["mitex"]


def display(s):
    return s.post("display")["display"]


def render(s, opts):
    s.renderer("Tinymist" if opts.interactive else "PDFium")


def projection(opts):
    original = ALL + '😀 Example #mi( `\\alpha` ) and #mitex("x") tail\n'
    visible = ALL + '😀 Example $\\alpha$ and $ x $ tail\n'
    with workspace("equations.typ", original, opts) as s:
        assert BUTTON in s.controls() and not mode(s)["active"]
        s.select(original.index("tail") + 1, 4)
        s.button(BUTTON)
        assert mode(s)["active"] and display(s) == visible, (mode(s), display(s))
        assert s.selection() == [visible.index("tail") + 1, 4]
        assert mode(s)["selection"]["start"] == original.encode().index(b"tail")
        assert not s.post("state")["chrome"]["tabs"][0]["dirty"]
        s.post("text", "edited")
        assert s.source() == original.replace("tail", "edited")
        render(s, opts)
        if opts.capture:
            s.snapshot("miTeX")
        s.key("cmd+alt+m")
        assert not mode(s)["active"] and display(s) == original.replace("tail", "edited")
        assert s.post("state")["chrome"]["tabs"][0]["dirty"]
        s.key("cmd+z")
        assert display(s).endswith("edited\n")
        s.restore()
    print("PASS miTeX exact spelling, Unicode selection and mode boundary", flush=True)


def editing(opts):
    with workspace("local.typ", "Start\n", opts, profile={"mitex_auto_enable": True}) as s:
        assert mode(s)["active"] and mode(s)["version"] == "0.2.7"
        s.select(6)
        s.post("paste", "$ frac $")
        s.key("left")
        s.key("left")
        s.key("ctrl+space")
        wait_for("local TeX completion", lambda: "completion.item.0" in s.controls())
        s.key("tab")
        assert display(s) == "Start\n$ \\frac{a}{b} $", display(s)
        s.post("text", "alpha")
        s.key("tab")
        s.post("text", "beta")
        s.key("tab")
        s.select(len(display(s)))
        s.post("paste", "\nHere is $\\gamma$.\n")
        expected = ALL + 'Start\n#mitex(" \\\\frac{alpha}{beta} ")\nHere is #mi("\\\\gamma").\n'
        assert s.source() == expected, s.source()
        render(s, opts)
        s.save(expected)
        s.select(len(display(s)))
        s.post("paste", "$frac")
        assert mode(s)["active"] and not mode(s)["valid"] and display(s).endswith("$frac")
        s.key("ctrl+space")
        wait_for("unfinished TeX completion", lambda: "completion.item.0" in s.controls())
        s.key("escape")
        s.key("cmd+s")
        wait_for("blocked miTeX save", lambda: s.focused("Cannot save miTeX"))
        s.key("escape")
        assert s.path.read_text() == expected
        s.button(BUTTON)
        assert mode(s)["active"] and not mode(s)["valid"]
        s.key("cmd+z")
        assert s.source() == expected and s.path.read_text() == expected
        s.key("cmd+alt+m")
        assert not mode(s)["active"] and display(s) == expected
        s.key("cmd+alt+m")
        assert mode(s)["active"] and s.source() == expected
        render(s, opts)
    print("PASS miTeX local TeX fields, hidden imports, save, unfinished recovery", flush=True)


def services(opts):
    original = "#let value=  3\n#value\n"
    profile = {"mitex_auto_enable": True, "auto_save": True, "auto_save_delay_ms": 250,
               "tex": {"embedded_formatting": False}}
    with workspace("services.typ", original, opts, profile=profile, extra=("--autosave",)) as s:
        s.select(len(original))
        s.post("paste", "$\\alpha$\n")
        raw = IMPORT + original + '#mi("\\\\alpha")\n'
        wait_for("automatic save uses generated Typst", lambda: s.path.read_text() == raw)
        s.trigger("edit.format")
        result = s.post("wait", "format")["format"]
        assert result["state"] == "done", result
        assert "#let value = 3" in display(s) and "$\\alpha$" in display(s), display(s)
        assert s.source().count("@preview/mitex") == 1
        wait_for("formatter autosave", lambda: s.path.read_text() == s.source())
        before = s.path.read_bytes()
        s.select(len(display(s)))
        s.post("paste", "$unfinished")
        assert not mode(s)["valid"]
        time.sleep(0.45)
        assert s.path.read_bytes() == before
        s.key("cmd+z")
        assert s.source().encode() == before
        render(s, opts)
        s.key("cmd+n")
        assert mode(s)["active"] and display(s) == ""
        s.post("text", "$")
        s.key("enter")
        assert display(s).splitlines()[0] == "$" and s.source().startswith(IMPORT.replace(": mi\n", ": mitex\n"))
        s.key("cmd+z")
        s.key("cmd+z")
        assert display(s) == ""
        s.key("cmd+w")
    print("PASS miTeX autosave, formatter, invalid autosave suppression and new documents", flush=True)


def guards(opts):
    for text in ("= Native\n$x$", '#import "other.typ": *', "#let mi(x) = x", "#let bad = ("):
        with workspace("guard.typ", text, opts, profile={"mitex_auto_enable": True}) as s:
            assert BUTTON not in s.controls() and not mode(s)["active"]
            s.key("cmd+alt+m")
            assert not mode(s)["active"] and s.source() == text
    print("PASS miTeX compatibility guards", flush=True)


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    projection(options)
    editing(options)
    services(options)
    guards(options)
