"""Compare terminal glyphs from a private PTY to the shell-free CLI example."""
import argparse
from document import configure, workspace, wait_for
from scenes import region, standalone
from terminal import start, run, terminal
from window_alignment import pixels

WIDE = "Icons with space   \uf418 branch   \U000f03d7 package   \ue7a8 rust"
NARROW = "Tight              a\uf418b a\U000f03d7b a\ue7a8b"
REFERENCE = "Reference          a b a b a b"


def exercise(opts):
    theme = "ocean-light" if opts.interactive else "forest-dark"
    with workspace("Symbols.typ", "= Terminal\n", opts, extra=("--ui-theme", theme)) as s:
        start(s, opts)
        s.trigger("view.maximize_panel")
        wait_for("terminal resize", lambda: terminal(s)["rows"] > 25)
        # Isolate blank cells in their own run, just like a private-use
        # glyph. This also keeps subpixel rounding identical for the b's.
        reference = REFERENCE.replace("a b", r"a\033[2m \033[22mb")
        run(s, r"printf '\033[2J\033[H" + r"\n".join((WIDE, NARROW, reference)) + r"\n'")
        wait_for("terminal sample", lambda: terminal(s)["text"].splitlines()[:3] == [WIDE, NARROW, REFERENCE])
        term = terminal(s)
        area = s.controls()["Terminal"]
        x = area["x"] - area["width"] / 2 + term["pad_x"]
        y = area["y"] - area["height"] / 2 + term["pad_y"]
        w, h = term["cell_w"], term["cell_h"]
        frame = s.post("snapshot")
        cli = dict(frame, path=standalone(opts, theme, "terminal-icons"))
        actual = pixels(opts.binary, frame)
        expected = pixels(opts.binary, cli)
        assert region(actual, (x, y, len(WIDE)*w, 2*h)) == region(expected, (x, y+3*h, len(WIDE)*w, 2*h)), (frame, cli)
        # Neighboring 'a' and 'b' glyphs must be identical to a blank middle cell.
        def cell(col, row, width=1):
            return region(actual, (x+col*w, y+row*h, width*w, h))
        for col in (20, 24, 28):
            assert cell(col-1, 1) == cell(col-1, 2) and cell(col+1, 1) == cell(col+1, 2), (col, frame)
            assert cell(col, 1) != cell(col, 2)
        if term.get("symbols"):
            # Three replacements by the same missing-character box cannot pass.
            def extent(col, row, width):
                data = cell(col, row, width)
                stride = len(data) // (h * actual[3] * 4)
                background = cell(1, 4)[:3]
                marks = [(i % stride, i // stride) for i in range(len(data)//4)
                         if abs(data[i*4] - background[0]) > 45]
                assert marks
                left, top = map(min, zip(*marks))
                right, bottom = map(max, zip(*marks))
                assert abs((top + bottom)/2 - h*actual[3]/2) < 3.5, (col, row, top, bottom)
                return right-left+1, bottom-top+1, len(marks)
            tight = [extent(c, 1, 1) for c in (20, 24, 28)]
            spaced = [extent(c, 0, 2) for c in (19, 30, 42)]
            assert len({x[2] for x in tight}) == len({x[2] for x in spaced}) == 3, (tight, spaced)
            assert all(a[0] < b[0] and a[1] < b[1] for a, b in zip(tight, spaced)), (tight, spaced)
            print("PASS three distinct terminal symbols, measured widths and vertical centers", flush=True)
        else:
            print("SKIP no installed Nerd Font for symbol shape checks", flush=True)
        if opts.capture:
            print("Capture PTY", frame["path"], flush=True)
            print("Capture terminal-icons", cli["path"], flush=True)
        assert s.source() == s.path.read_text() == "= Terminal\n"
        print("PASS shell-free CLI and real PTY pixels, adjacent text and terminal resize", flush=True)


if __name__ == "__main__":
    exercise(configure(argparse.ArgumentParser()))
