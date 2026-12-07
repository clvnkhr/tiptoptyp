"""Native focus round trip for an inactive editor with a live PDF preview."""

import time

from desktop_ui_tex_journeys import TEX_SOURCE


PARKED_PANES_SOURCE = "% Parking fixture\n" + TEX_SOURCE
PARKED_PANES_DRAFT = "% xParking fixture\n" + TEX_SOURCE
PARKED_PANES_EDITED = "% aParking fixture\n" + TEX_SOURCE
PARKED_PANES_DELAY_MS = 500
SNAPSHOTS = ("source_snapshot_frozen", "explorer_snapshot_frozen", "terminal_snapshot_frozen")


def prepare_parked_panes_fixture(directory):
    path = directory / "journey.tex"
    path.write_text(PARKED_PANES_SOURCE, encoding="utf-8")
    return path


def same_pdf(document, before):
    fields = ("preview_tab_id", "preview_path", "preview_backend",
              "preview_page", "preview_pages", "preview_zoom")
    return document["preview_pdfium_ready"] and all(document[field] == before[field] for field in fields)


class ParkedPanesJourney:
    def parked_panes(self):
        # Change genuine preferences through the normal settings editor. The
        # app/session are isolated for this focused journey.
        self.tex_settings([
            ('"park_inactive_after_ms": 60000',
             f'"park_inactive_after_ms": {PARKED_PANES_DELAY_MS}'),
            ('"auto_save": true', '"auto_save": false'),
        ])
        path = self.directory / "journey.tex"
        self.wait("fixture has a PDFium page", lambda d:
                  d["preview_pdfium_ready"] and d["preview_pages"] > 0
                  and d["preview_path"] == str(path), timeout=25)
        if not self.snapshot()["document"]["explorer_visible"]:
            self.key(18)  # Cmd+1 toggles Explorer.
            self.wait("Explorer is visible before it can be parked", lambda d: d["explorer_visible"])
        if self.snapshot()["document"]["panel"] is None:
            self.key(23)  # Cmd+5 toggles the bottom panel.
            self.wait("bottom panel is visible", lambda d: d["panel"] is not None)
        self.click("panel.terminal")
        self.wait("Terminal publishes its first content", lambda d:
                  d["panel"] == "Terminal" and d["terminal_content_revision"], timeout=8)
        self.click("editor.source")
        self.key(126)  # Cmd+Up moves to the start of the source.
        self.wait("the source editor owns the first caret", lambda d:
                  d["editor_keyboard_focused"] and d["cursor"] == [0, 0])
        self.repeat_key(124, 2)  # Put the caret inside the leading TeX comment.
        self.wait("caret is after the comment prefix", lambda d: d["cursor"] == [2, 2])
        self.key(7, "none")  # x
        self.source_is(PARKED_PANES_DRAFT)
        self.key(123, "shift")
        before = self.wait("one unsaved character is selected in the source", lambda d:
                           d["focused"] is True and d["editor_keyboard_focused"]
                           and d["cursor"] == [2, 3] and d["dirty"] and not d["auto_save"]
                           and d["preview_pdfium_ready"] and d["preview_pages"] > 0)["document"]
        if any(before[field] for field in SNAPSHOTS):
            raise AssertionError("a focused pane was already parked")
        title = next(window["AXTitle"] for window in self.native("windows")["windows"]
                     if window.get("AXFocused") and window["AXTitle"].startswith(path.name))

        began = time.monotonic()
        self.native("finder")
        parked = self.wait("all three panes park while their PDF stays live", lambda d:
                           d["focused"] is False and d["background_activity"] == "parked"
                           and all(d[field] for field in SNAPSHOTS)
                           and same_pdf(d, before), timeout=8)["document"]
        if self.native("foreground")["pid"] == self.process.pid:
            raise AssertionError("the fixture app became foreground during parking")
        elapsed_ms = round((time.monotonic() - began) * 1000, 1)
        for field in ("active_tab_id", "revision", "source_fingerprint", "source_bytes",
                      "cursor", "dirty", "terminal_count", "explorer_visible", "panel"):
            if parked[field] != before[field]:
                raise AssertionError(f"parked window changed {field}")
        self.stable_state(lambda d: d["focused"] is False and same_pdf(d, before)
                          and all(d[field] for field in SNAPSHOTS), frames=3)
        self.record("parked_panes.parked", elapsed_ms=elapsed_ms,
                    configured_delay_ms=PARKED_PANES_DELAY_MS,
                    preview_pages=parked["preview_pages"], viewport=parked["viewport"])

        self.native("activate")
        self.native("raise", title)
        # Send a real key without clicking or moving the caret after thaw.
        self.key(0, "none")  # a
        self.source_is(PARKED_PANES_EDITED)
        self.wait("the first key replaces the preserved selection", lambda d:
                  d["focused"] is True and d["editor_keyboard_focused"] and d["cursor"] == [3, 3]
                  and all(not d[field] for field in SNAPSHOTS))
        self.key(6)  # Cmd+Z
        self.source_is(PARKED_PANES_DRAFT)
        self.wait("Undo preserves the original draft and its preview", lambda d:
                  d["dirty"] and d["active_tab_id"] == before["active_tab_id"] and same_pdf(d, before))
        if path.read_text(encoding="utf-8") != PARKED_PANES_SOURCE:
            raise AssertionError("parking saved or replaced the fixture's on-disk source")
        self.record("parked_panes.restored", viewport=before["viewport"], first_key=True,
                    undo_preserved_draft=True)

        self.tex_settings([('"park_inactive_windows": true', '"park_inactive_windows": false')])
        self.native("finder")
        self.wait("fixture loses focus with parking switched off", lambda d: d["focused"] is False)
        deadline = time.monotonic() + (PARKED_PANES_DELAY_MS + 100) / 1000
        still_live = self.wait("the pane widgets stay active beyond the configured delay", lambda d:
                               time.monotonic() >= deadline and d["focused"] is False
                               and d["background_activity"] == "engaged"
                               and not any(d[field] for field in SNAPSHOTS)
                               and same_pdf(d, before))["document"]
        if self.native("foreground")["pid"] == self.process.pid:
            raise AssertionError("the fixture app became foreground during the opt-out check")
        self.record("parked_panes.opted_out", viewport=still_live["viewport"],
                    configured_delay_ms=PARKED_PANES_DELAY_MS)
        self.native("activate")
        self.native("raise", title)
