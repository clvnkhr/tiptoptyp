"""Review current spelling words from two live windows in one Settings batch."""

import time

from desktop_ui_journeys import fingerprint
from desktop_ui_tex_journeys import harper_fresh
from desktop_ui_keys import Key


PRIMARY_SOURCE = "We inspect qzorthal today.\n"
SECONDARY_SOURCE = "This sentence contains a misspelld word.\nThis is the the simple result.\n"
DICTIONARY = "misspelld\nqzorthal"


def prepare_dictionary_batch_fixture(directory):
    primary = directory / "dictionary-first.typ"
    primary.write_text(PRIMARY_SOURCE, encoding="utf-8")
    (directory / "dictionary-second.typ").write_text(SECONDARY_SOURCE, encoding="utf-8")
    return primary


class DictionaryBatchJourney:
    def wait_dictionary_owner(self, viewport, description, predicate, timeout=15):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            document = self.snapshot(viewport)["document"]
            if predicate(document):
                return document
            time.sleep(0.05)
        raise AssertionError("timed out: " + description)

    def dictionary_batch(self):
        first = self.directory / "dictionary-first.typ"
        second = self.directory / "dictionary-second.typ"
        first_viewport = self.snapshot()["document"]["viewport"]
        self.settings()
        self.setting_section("Harper spelling", "Harper spelling and grammar")
        if self.snapshot()["document"]["ltex"]["enabled"]:
            self.click("settings.ltex.enabled")
        if not self.snapshot()["document"]["harper_enabled"]:
            self.click("settings.harper.enabled")
        self.wait("the fixture uses only Harper spelling", lambda d:
                  d["harper_enabled"] and not d["ltex"]["enabled"])
        self.close_settings()
        self.wait("Harper reports the first window's spelling word", lambda d:
                  harper_fresh(d, PRIMARY_SOURCE, first, [[1, 12]]), timeout=20)

        self.multiple_windows = True
        self.key(Key.O, "cmd+alt")
        self.wait_native_button("Open", require_enabled=False)
        self.key(Key.G, "cmd+shift")
        self.wait_native_path_entry()
        self.key(Key.A)
        self.native("text", str(second))
        self.key(Key.RETURN, "none")
        self.wait_native_button("Open")
        self.native("ax-press-title", "Open")
        opened = self.wait("the second window reports both spelling and grammar", lambda d:
                           d["viewport"] != first_viewport
                           and harper_fresh(d, SECONDARY_SOURCE, second, [[1, 26], [2, 9]]),
                           timeout=20)["document"]
        first_title = first.name + " — tiptoptyp"
        self.native("raise", first_title)
        self.native_wait("the first document has native focus", lambda windows:
                         any(window["AXTitle"] == first_title and window.get("AXFocused")
                             for window in windows))
        settings_windows = self.settings()
        settings_title = next(window["AXTitle"] for window in settings_windows
                              if "Settings" in window["AXTitle"] and window.get("AXFocused"))
        self.key(Key.F)
        self.wait_target("settings.search", focused=True)
        self.key(Key.A)
        self.native("text", "Personal dictionary")
        self.wait_target("settings.result.Personal dictionary")
        self.key(Key.RETURN, "none")
        editor = "settings.harper.dictionary"
        rows = ("settings.dictionary.word.0", "settings.dictionary.word.1")
        self.wait_target(editor, focused=True)
        deadline = time.monotonic() + 3
        while True:
            targets = self.snapshot()["targets"]
            if all(targets.get(target, {}).get("height", 0) > 0 for target in (editor, *rows)):
                break
            if time.monotonic() >= deadline:
                raise AssertionError("The personal dictionary and its checklist did not scroll into view")
            time.sleep(0.05)
        if any(targets[target]["x"] <= targets[editor]["x"] for target in rows):
            raise AssertionError("The spelling checklist is not beside the dictionary field")
        if targets["settings.dictionary.add"]["enabled"]:
            raise AssertionError("Add is enabled without a selection")
        if self.capture_review:
            self.capture_viewport("settings")

        self.wait_target(editor, focused=True)
        for _ in range(4):
            self.key(Key.TAB, "none")
            if self.snapshot()["targets"][rows[0]]["focused"]:
                break
        else:
            raise AssertionError("The first spelling word could not be reached with Tab")
        self.key(Key.SPACE, "none")
        self.key(Key.DOWN, "none")
        self.wait_target(rows[1], focused=True)
        self.key(Key.SPACE, "none")
        unchanged = self.snapshot(first_viewport)["document"]
        if unchanged["harper_dictionary_fingerprint"] != fingerprint(""):
            raise AssertionError("Checking words changed the live dictionary before submitting")

        self.wait_target("settings.dictionary.add")
        self.key(Key.RETURN, "none")
        self.wait_dictionary_owner(first_viewport, "first window accepted the complete batch", lambda d:
                                   d["harper_dictionary_fingerprint"] == fingerprint(DICTIONARY)
                                   and harper_fresh(d, PRIMARY_SOURCE, first, []))
        self.wait_dictionary_owner(opened["viewport"], "second window retained only its grammar problem",
                                   lambda d: d["harper_dictionary_fingerprint"] == fingerprint(DICTIONARY)
                                   and harper_fresh(d, SECONDARY_SOURCE, second, [[2, 9]]))
        if first.read_text(encoding="utf-8") != PRIMARY_SOURCE or second.read_text(encoding="utf-8") != SECONDARY_SOURCE:
            raise AssertionError("Adding to the dictionary edited source files")
        self.record("dictionary.batch", windows=2, selected=2, remaining_spelling=0, remaining_grammar=1)
        self.native("close", settings_title)
        self.native_wait("Settings closes and the first document regains native focus", lambda windows:
                         all(window["AXTitle"] != settings_title for window in windows)
                         and any(window["AXTitle"] == first_title and window.get("AXFocused")
                                 for window in windows))
