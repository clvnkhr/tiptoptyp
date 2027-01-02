"""All named destinations, display labels and common queries on a real Settings host."""
import argparse
import re

from document import configure, workspace
from parity import blood, mapping, rust, TARGETS
from settings_search import search, owner
from window_alignment import PROFILE, frame_check

SERVICE = {"refresh_binary_status", "project_root", "toolchain_status", "ui_screenshots"}


# The destination IDs and old TeX search phrases remain valid. These
# settings also control Typst, so their visible names are shared.
SHARED_HINTS = {
    "tex_number_hints": ("Reference and label numbers", "TeX reference and label numbers"),
    "tex_citation_summaries": ("Inline citation summaries", "TeX citation summaries"),
    "tex_label_counts": ("Inline label usage counts", "TeX label usage counts"),
    "tex_resolved_paths": ("Inline file hints", "TeX resolved file paths"),
}


def targets():
    app = rust("app").split("settings_targets! {", 1)[1]
    ids = dict(re.findall(r'(\w+) => "(\w+)"', app.split("}", 1)[0]))
    labels = dict(re.findall(r'Self::(\w+) => "([^"]+)"', app.split("const fn label(", 1)[1].split("\n    }", 1)[0]))
    links = re.findall(r'destination\("([^"]+)","([^"]+)","([^"]+)"', blood("settings_links"))
    locations = mapping(TARGETS)
    expected = {"auto_hide_scrollbars": "Auto-hide scrollbars"}
    for member, key in ids.items():
        if locations[key] not in ("Deferred", "Removed"):
            name = "user_dictionary" if key == "harper_dictionary" else key
            expected[name] = SHARED_HINTS[key][0] if key in SHARED_HINTS else labels[member]
    assert {k: title for k, _, title in links} == expected
    assert len(links) == len(set(row for _, row, _ in links)) == 88
    return links, ids


def landed(s, key, row):
    state = s.post("settings")
    if key in SERVICE:
        assert state["focus"] == "services" and s.post("services")["services"], state
        s.key("escape")
        return
    focus = row if row.startswith("settings.") else "settings." + row
    if key == "comment_controls":
        focus = "settings.comments.both.off"
    assert state["focus"] == focus and state["selectedKey"] == row and state["results"] == 0, (key, row, state)
    if key != "comment_controls":
        assert state["highlight"], state


def exercise(opts, frames):
    links, ids = targets()
    theme = "forest-dark" if opts.interactive else "ocean-light"
    with workspace("Destinations.typ", "= Destinations\n\nPrivate example.", opts, profile=PROFILE,
                   extra=("--ui-theme", theme)) as s:
        s.renderer("Tinymist" if opts.interactive else "PDFium")
        s.select(2, 6)
        initial = owner(s)
        path = s.path.parent / "prefs/app.ron"
        old = path.read_bytes()
        s.key("cmd+,")
        for k, row, title in links:
            for term in (k, title, SHARED_HINTS[k][1]) if k in SHARED_HINTS else (k, title):
                state = search(s, term)
                assert state["selectedKey"] == row, (term, row, state)
            s.key("enter")
            landed(s, k, row)
        print("PASS 88 target IDs, 88 labels, legacy TeX searches and Enter navigation")
        queries = rust("app/settings_navigation").split("fn common_searches_rank", 1)[1].split("assert_eq!", 1)[0]
        pairs = re.findall(r'\("([^"]+)", (\w+)\)', queries)
        assert len(pairs) == 14
        for query, member in pairs:
            key = ids[member]
            row = next(row for k, row, _ in links if k == key)
            assert search(s, query)["selectedKey"] == row, query
            s.key("enter")
            landed(s, key, row)
        print("PASS 14 Rust Settings search phrases and their exact destinations")
        s.post("resize", 405, 340)
        for key, row, _ in links:
            s.post("setting", key)
            landed(s, key, row)
            if key not in SERVICE:
                assert not s.post("settings")["query"]
            if opts.capture and key in {"interface_scale", "tex_citation_summaries", "biber_cache", "line_numbers"}:
                frames.append((dict(s.post("snapshot"), label=key), s.post("controls")["controls"], "Settings"))
        try:
            s.post("setting", "reset")
        except RuntimeError as exc:
            assert "Unknown Settings destination" in str(exc)
        else:
            raise AssertionError("A non-destination should not be invoked")
        s.key("cmd+w")
        assert owner(s) == initial and path.read_bytes() == old and s.path.read_text() == s.source()
        print("PASS 88 compact deep links preserve selections, disk, preview and settings")


if __name__ == "__main__":
    options = configure(argparse.ArgumentParser())
    group = []
    exercise(options, group)
    if group:
        frame_check(options, group, "destinations")
