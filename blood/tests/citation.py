"""Import real BibTeX and RIS files with Blood UI in a private project."""
import argparse
import sys
from pathlib import Path
from document import ROOT, workspace, configure, wait_for

sys.path.insert(0, str(ROOT / "scripts"))
import desktop_ui_citation_journeys as original

FILES = {"references.bib": original.CITATION_EXISTING,
         "citation-metadata.bib": original.CITATION_METADATA,
         "downloaded.ris": original.CITATION_RIS.encode("utf-16")}
SOURCE = original.CITATION_SOURCE
PREFS = {"preview_follow_edits": False, "tex": {"texlab_enabled": False},
         "bibliography": {"format_on_manual_save": False}}


def dialog(s, phase):
    wait_for("Import Citation", lambda: s.focused("Import Citation"))
    state = s.post("citation")
    assert state["phase"] == phase, state
    return state


def field(s, name, text):
    s.post("focus", "citation." + name)
    s.key("cmd+a")
    s.post("paste", text)


def open_file(s, name):
    s.button("citation.open_file")
    assert s.focused("Open")
    s.key("cmd+a")
    s.post("text", str(s.path.parent / name))
    s.key("enter")


def start(s, palette=False):
    if palette:
        s.key("cmd+shift+p")
        s.post("text", "Import citation")
        s.key("enter")
    else:
        s.trigger("file.import_citation")
    dialog(s, "query")


def paste(s, entry):
    start(s)
    s.post("paste", entry)
    s.key("enter")
    return dialog(s, "review")


def receipt(s, key, added, tab=None):
    state = dialog(s, "completed")
    assert state["added"] is added and state["key"] == key, state
    s.key("escape")
    assert s.focused(tab or s.path.name)


def files(opts):
    with workspace("paper.typ", SOURCE, opts, FILES, PREFS) as s:
        bib = s.path.parent / "references.bib"
        start(s, True)
        s.post("text", original.CITATION_DOI)
        s.key("enter")
        assert "isolated session" in dialog(s, "query")["notice"]
        open_file(s, "citation-metadata.bib")
        state = dialog(s, "review")
        assert state["provider"] == "BibTeX file"
        assert state["fields"]["bibtex"] == original.CITATION_METADATA.strip()
        s.key("backspace")
        assert dialog(s, "query")["fields"]["query"] == original.CITATION_DOI
        s.key("cmd+w")
        assert s.source() == SOURCE and bib.read_text() == original.CITATION_EXISTING
        s.select(4, 8)
        start(s)
        open_file(s, "downloaded.ris")
        state = dialog(s, "review")
        assert state["provider"] == "RIS file"
        assert state["fields"]["key"] == original.CITATION_CANONICAL_KEY, state
        assert state["fields"]["bibtex"] == original.CITATION_RIS_BIBTEX, state
        assert Path(state["fields"]["destination"]).resolve() == bib, state
        if opts.capture:
            s.snapshot("RIS review")
        s.button("citation.canonical_key")
        assert dialog(s, "review")["fields"]["key"] == original.CITATION_RIS_KEY
        s.button("citation.canonical_key")
        assert dialog(s, "review")["fields"]["key"] == original.CITATION_CANONICAL_KEY
        field(s, "key", original.CITATION_KEY + "x")
        s.key("backspace")
        field(s, "bibtex", original.CITATION_EDITED)
        s.key("shift+enter")
        assert dialog(s, "review")["fields"]["bibtex"] == original.CITATION_EDITED + "\n"
        s.button("citation.copy")
        assert s.post("clipboard")["clipboard"] == original.CITATION_IMPORTED
        assert bib.read_text() == original.CITATION_EXISTING
        s.post("focus", "citation.bibtex")
        s.key("enter")
        receipt(s, original.CITATION_KEY, True)
        reviewed = original.citation_artifact(bib, original.CITATION_EXISTING)
        assert s.source() == original.CITATION_APPLIED
        s.key("cmd+z")
        assert s.source() == s.path.read_text() == SOURCE and s.selection() == [4, 8]
        paste(s, original.CITATION_METADATA)
        s.key("enter")
        receipt(s, original.CITATION_KEY, False)
        assert bib.read_text() == reviewed and s.source() == original.CITATION_APPLIED
        s.key("cmd+z")
        assert (s.path.parent / "downloaded.ris").read_bytes() == FILES["downloaded.ris"]
        assert (s.path.parent / "citation-metadata.bib").read_text() == original.CITATION_METADATA
    print("PASS palette, file chooser, back, Cmd-W, UTF-16 RIS, canonical and manual keys, copy, import, exact undo and DOI reuse")


def invalid(opts):
    with workspace("guard.typ", SOURCE, opts, {**FILES, "bad.bib": "@book{x}\n@book{y}",
                                               "huge.bib": "x" * 262145}, PREFS) as s:
        bib = s.path.parent / "references.bib"
        start(s)
        for name in ("bad.bib", "huge.bib"):
            open_file(s, name)
            assert dialog(s, "query")["notice"]
        open_file(s, "citation-metadata.bib")
        for name, val, error in (("key", "invalid key", "letters"), ("key", "eXisting2020", "different entry"),
                                 ("key", "new", None), ("bibtex", "@article{invalid", "complete")):
            field(s, name, val)
            if error:
                s.key("enter")
                state = dialog(s, "review")
                assert error in state["notice"], state
                assert bib.read_text() == original.CITATION_EXISTING
        field(s, "bibtex", original.CITATION_METADATA)
        other = original.CITATION_EXISTING + "\n@misc{other,title={external edit}}\n"
        bib.write_text(other)
        s.key("enter")
        assert "changed on disk" in dialog(s, "review")["notice"]
        assert bib.read_text() == other
        s.button("citation.insert")
        s.key("enter")
        receipt(s, "new", True)
        assert bib.read_text().startswith(other) and s.source() == SOURCE
    print("PASS oversized file, multiple entries, key conflict, invalid edit, external change, retry without insertion")


def tex(opts):
    source = r"\documentclass{article}\addbibresource{library.bib}\begin{document}REF\end{document}"
    with workspace("cite.tex", source, opts, profile=PREFS) as s:
        bib = s.path.parent / "library.bib"
        s.select(source.index("REF"), 3)
        state = paste(s, "@article{raw, author={García, Jan},title={New paper},year=2022}")
        assert state["fields"]["key"] == "garcia2022NewPaper", state
        field(s, "pattern", "kebabcase names(1) year")
        assert dialog(s, "review")["fields"]["key"] == "garcia-2022"
        s.key("enter")
        receipt(s, "garcia-2022", True)
        assert s.source() == source.replace("REF", r"\cite{garcia-2022}")
        assert bib.read_text().startswith("@article{garcia-2022,")
        s.key("cmd+z")
        assert s.source() == source
        s.post("open", str(bib))
        saved = s.source()
        s.replace(saved + "% local\n")
        s.trigger("tabs.previous")
        paste(s, "@book{Other,title={Other}}")
        s.key("enter")
        assert "Save or reload" in dialog(s, "review")["notice"]
        s.key("escape")
        assert s.source() == source and bib.read_text() == saved
        s.trigger("tabs.next")
        assert s.source() == saved + "% local\n"
        s.replace(saved)
        state = paste(s, "@book{Other,title={Other}}")
        assert "insert" not in state["fields"]
        s.key("enter")
        receipt(s, "Other", True, bib.name)
        assert s.source() == bib.read_text() and s.source().startswith(saved)
        assert not s.post("state")["chrome"]["tabs"][1]["dirty"]
    print("PASS TeX insertion, Unicode and custom patterns, new file, dirty tab refusal and clean bibliography reload")


def large(opts):
    big = "% filler\n" * 10400 + original.CITATION_EXISTING
    with workspace("large.bib", big, opts, profile=PREFS) as s:
        paste(s, original.CITATION_METADATA)
        s.key("enter")
        wait_for("background plan result", lambda: "Done" in s.controls())
        receipt(s, "example2026ADeterministic", True)
        assert s.source() == s.path.read_text() and s.source().startswith(big)
    print("PASS large bibliography worker, result ownership and append")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    files(options)
    invalid(options)
    tex(options)
    large(options)
