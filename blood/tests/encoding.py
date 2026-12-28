"""Exercise every legacy import route with originals preserved byte for byte."""
import argparse
import tempfile
from pathlib import Path

from document import configure, opened, workspace
from menus import closed, menu

GOLDENS = Path(__file__).resolve().parents[2] / "manual-tests" / "encodings"
MAIN = "= Test\n"
PROFILE = {"auto_save": False, "tex": {"build_enabled": False}, "ltex": {"enabled": False}}


def examples():
    for stem, label in (("gb18030", "GB18030 / GBK / GB2312"), ("big5", "Big5"), ("shift-jis", "Shift-JIS"),
                        ("windows-1252", "Windows-1252")):
        yield (stem + ".tex", label, (GOLDENS / f"{stem}.tex").read_bytes(),
               (GOLDENS / f"{stem}.expected.txt").read_text())
    for enc, label, text in (("euc_jp", "EUC-JP", "日本の家"), ("iso2022_jp", "ISO-2022-JP", "東京の家"),
                             ("euc_kr", "EUC-KR", "안녕하세요"), ("mac_roman", "Mac Roman", "Montréal — café"),
                             ("latin-1", "ISO-8859-1", "Español"), ("utf-16", "UTF-16", "😀 Ω"),
                             ("utf-16-le", "UTF-16 LE", "😀 Ω"), ("utf-16-be", "UTF-16 BE", "😀 Ω")):
        yield enc + ".txt", label, text.encode(enc), text


def legacy(s, name, explicit=False):
    path = s.path.with_name(name)
    if explicit:
        s.trigger("file.encoding")
        assert s.focused("Open")
        s.key("cmd+a")
        s.post("text", str(path))
        s.key("enter")
    else:
        s.post("open", str(path))
    active = menu(s, "Import legacy text")
    assert active["count"] == 12 and s.source() == MAIN
    return active["ticket"]


def converted(s, expected):
    closed(s)
    tab = s.post("state")["chrome"]["tabs"][-1]
    assert tab["dirty"] and tab["path"] == "" and s.source() == expected, (tab, s.source()[:72])
    s.replace("")
    s.key("cmd+w")
    assert s.source() == MAIN and len(s.post("state")["chrome"]["tabs"]) == 1


def choices(opts):
    files = {name: data for name, _, data, _ in examples()}
    with workspace("Legacy.typ", MAIN, opts, files=files, profile=PROFILE) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        for name, label, data, expected in examples():
            ticket = legacy(s, name, name == "iso2022_jp.txt")
            s.button(label)
            preview = s.post("menu")["encoding"]
            assert preview["valid"] and preview["bytes"] == len(expected.encode()), (label, preview, expected)
            if name == "shift-jis.tex":
                if opts.capture:
                    s.snapshot("Shift-JIS")
                s.post("resize", 640, 400)
                assert menu(s, "Import legacy text")["ticket"] == ticket
                s.button("encoding.next")
                s.key("up")
                assert s.post("menu")["menu"]["selected"] == "CP932"
                if opts.capture:
                    s.snapshot("compact")
                s.post("resize", 1200, 800)
            s.button("Open converted copy")
            converted(s, expected)
            assert s.path.with_name(name).read_bytes() == data
    print("PASS four Rust fixtures and eight additional round trips, explicit file picker, resizing, unsaved UTF-8")


def guards(opts):
    text = ("café 日本😀\n" * 10500) + "end\n"
    original = text.encode("utf-16")
    with workspace("Safe.typ", MAIN, opts, files={"broken.tex": b"\x81", "nul.txt": b"abc\0def",
                                                 "long.txt": original, "Next.typ": "Next"}, profile=PROFILE) as s:
        for name in ("broken.tex", "nul.txt"):
            legacy(s, name)
            assert not s.post("menu")["encoding"]["valid"] and "encoding.open" not in s.controls()
            if opts.capture and name == "broken.tex":
                s.snapshot("invalid")
            s.key("enter")
            assert s.source() == MAIN and s.menu_open("Import legacy text")
            s.button("Cancel")
            closed(s)
        legacy(s, "long.txt")
        s.button("UTF-16")
        view = s.post("menu")["encoding"]
        assert view["parts"] >= 2 and view["valid"] and view["bytes"] == len(text.encode()), view
        s.post("wheel", 0, 124, 645, 375)
        assert s.post("menu")["encoding"]["first"] > 0
        s.button("encoding.after")
        assert s.post("menu")["encoding"]["part"] == 1
        s.key("home")
        assert s.post("menu")["encoding"]["part"] == 0
        s.path.with_name("long.txt").write_bytes(b"external change")
        s.button("Windows-1252")
        s.button("UTF-16")
        assert s.post("menu")["encoding"]["bytes"] == len(text.encode())
        s.key("enter")
        converted(s, text)
        assert s.path.with_name("long.txt").read_bytes() == b"external change"
        legacy(s, "broken.tex")
        s.key("escape")
        closed(s)
        legacy(s, "broken.tex")
        s.post("window", "deactivate")
        s.post("window", "activate")
        closed(s)
        assert s.source() == s.path.read_text() == MAIN
        legacy(s, "broken.tex")
        s.button("Mac Roman")
        open_copy = s.controls()["encoding.open"]
        s.post("pointer", "down", open_copy["x"], open_copy["y"])
        s.post("open", str(s.path.with_name("Next.typ")))
        s.post("pointer", "up", open_copy["x"], open_copy["y"])
        closed(s)
        assert s.source() == "Next" and len(s.post("state")["chrome"]["tabs"]) == 2
    print("PASS disabled acceptance, NUL and partial bytes, long preview, immutable snapshot, focus loss and Escape")


def startup(opts):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder).resolve()
        dest = root / "Start.tex"
        original = (GOLDENS / "shift-jis.tex").read_bytes()
        dest.write_bytes(original)
        with opened(dest, opts, root, initial_menu="Import legacy text") as s:
            assert menu(s, "Import legacy text")["owner"] == 0
            s.button("Shift-JIS")
            s.key("enter")
            assert s.source() == (GOLDENS / "shift-jis.expected.txt").read_text()
            assert s.post("state")["chrome"]["tabs"][0]["path"] == ""
            s.replace("")
        assert dest.read_bytes() == original
    print("PASS direct launch into legacy preview with no prior document")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    choices(options)
    guards(options)
    startup(options)
