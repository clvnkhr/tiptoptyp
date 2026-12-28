"""Unicode warnings work independently of grammar services and preserve original bytes."""
import argparse

from document import configure, wait_for, workspace
from settings_search import prefs, search
from sticky import units

PROFILE = {"unicode_warnings": True, "auto_save": False, "english_grammar": False, "ltex": {"enabled": False}}
SAMPLE = ("= Énergie 🍏\n\nA\u200bB with a non-breaking space\u00a0here.\n"
          "This letter looks Latin in m\u0430p, but not in мама.\n"
          "// diag: off\n// hidden \u00ad\n// diag: on\n"
          "Here is a full-width digit ７ and a narrow\u202fspace.\n")


def warnings(s):
    status = s.post("wait", "writing", 10000)
    assert not status["harper"] and not status["ltex"]
    return [item for item in status["issues"] if "Unicode" in item["group"]]


def toggle(s, enabled):
    s.key("cmd+,")
    assert search(s, "invisible Unicode")["selected"] == "Warn about invisible Unicode"
    s.key("return")
    s.key("space")
    wait_for("Unicode setting applied", lambda: prefs(s)["unicode_warnings"] is enabled)
    s.key("cmd+w")


def run(opts):
    engine = "Tinymist" if opts.interactive else "PDFium"
    with workspace("Lookalikes.typ", SAMPLE, opts, files={"plain.typ": "Text.\n"}, profile=PROFILE) as s:
        s.renderer(engine)
        s.trigger("view.problems")
        original = warnings(s)
        codes = ["200B", "00A0", "0430", "FF17", "202F"]
        assert [i["label"][2:6] for i in original] == codes, original
        assert all(not i["buttons"] and i["group"] == "Help · Unicode" for i in original)
        for i, code in enumerate(codes):
            detail = original[i]
            index = next(j for j, entry in enumerate(s.post("panel")["rows"]) if entry["row"]["value"] == detail["value"])
            s.button(f"problem.{index}")
            position = SAMPLE.index(chr(int(code, 16)))
            assert s.selection() == [units(SAMPLE[:position]), 1], (s.selection(), code)
            if opts.capture and code == "0430":
                s.snapshot("Invisible and mixed-script characters")
        toggle(s, False)
        assert not warnings(s)
        toggle(s, True)
        assert warnings(s)[0]["value"] != original[0]["value"]
        s.replace("\u200c" * 7000)
        s.replace("No warning here.\n")
        assert not warnings(s)
        s.replace(SAMPLE)
        s.post("open", str(s.path.with_name("plain.typ")))
        wait_for("new tab", lambda: s.focused("plain.typ"))
        assert not warnings(s)
        s.key("cmd+w")
        assert len(warnings(s)) == len(codes)
        assert s.path.read_text() == s.source() == SAMPLE
    print("PASS", engine, "Unicode-only diagnostics, exact scalar jumps, controls, edits, owner switch and recovery")


if __name__ == "__main__":
    run(configure(argparse.ArgumentParser()))
