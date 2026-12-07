"""Exercise Vim editing and settings through an isolated native window."""

from desktop_ui_journeys import fingerprint


SOURCE = "one two three\nécole beta\ntail\n"
REMAPPINGS = '{"normal:H":"0","insert:jk":"<Esc>","normal:<C-w>a":"<C-w>j"}'
KEY_CODES = {
    "0": 29, "2": 19, "a": 0, "d": 2, "g": 5, "h": 4, "i": 34, "j": 38,
    "k": 40, "l": 37, "p": 35, "u": 32, "v": 9, "w": 13, "x": 7, "y": 16,
}


def prepare_vim_fixture(directory):
    source = directory / "vim-mode.txt"
    source.write_text(SOURCE, encoding="utf-8")
    return source


class VimModeJourney:
    def vim_keys(self, keys):
        for key in keys:
            self.key(KEY_CODES[key.lower()], "shift" if key.isupper() else "none")

    def vim_state(self, description, mode, source, cursor=None):
        expected = fingerprint(source)
        return self.wait(
            description,
            lambda d: d["vim_mode"] == mode
            and d["source_fingerprint"] == expected
            and (cursor is None or d["cursor"] == cursor),
        )

    def reveal_vim_setting(self, title):
        self.key(3)  # Cmd+F owns Settings search.
        self.wait_target("settings.search", focused=True)
        self.key(0)  # Cmd+A.
        self.native("text", title)
        self.wait_target(f"settings.result.{title}")
        self.key(36, "none")
        self.wait(f"Settings reveals {title}", lambda d: d["settings_highlight"] == title)

    def focus_vim_source(self):
        self.focus_document_window()
        self.click("editor.source")
        self.wait_target("editor.source", focused=True)

    def check_vim_remaps(self, source):
        self.vim_keys("gg0l")
        self.vim_state("Normal navigation places the caret after the first scalar", "normal", source, [1, 1])
        self.vim_keys("H")
        self.vim_state("The remapped H moves to column zero", "normal", source, [0, 0])
        self.vim_keys("ijk")
        self.vim_state("The remapped jk returns to Normal without inserting either key", "normal", source)

    def vim_panel(self, suffix):
        self.key(KEY_CODES["w"], "ctrl")
        self.vim_keys(suffix)

    def check_vim_panels(self, source):
        self.vim_panel("h")
        self.wait_target("explorer.section.Files", focused=True)
        self.vim_panel("a")  # Custom Normal mapping from outside the editor.
        self.wait(
            "Explorer navigation moves from Files to another subpanel",
            lambda d: d["explorer_focused"] in ("Git", "Contents"),
        )
        self.key(KEY_CODES["w"], "ctrl")
        self.key(126, "none")  # The Up alias takes the same focus path as k.
        self.wait_target("explorer.section.Files", focused=True)
        self.vim_panel("w")
        self.wait_target("editor.source", focused=True)
        self.vim_panel("W")
        self.wait_target("explorer.section.Files", focused=True)
        self.vim_panel("l")
        self.wait_target("editor.source", focused=True)
        self.vim_panel("j")
        self.wait("Down moves from the source to Problems", lambda d: d["panel"] == "Problems")
        self.vim_panel("k")
        self.wait_target("editor.source", focused=True)
        self.vim_state("Panel navigation leaves the source unchanged", "normal", source)

    def vim_mode(self):
        path = self.directory / "vim-mode.txt"
        self.vim_state("Vim mode starts off in a fresh profile", None, SOURCE)
        self.settings()
        self.reveal_vim_setting("Auto-save")
        self.key(49, "none")  # Space toggles the focused Settings checkbox.
        self.wait("Auto-save is disabled for explicit save checks", lambda d: not d["auto_save"])
        self.close_settings()

        start = SOURCE
        self.focus_vim_source()
        self.key(126)  # Cmd+Up, document start outside Vim mode.
        self.vim_keys("x")
        self.vim_state("Vim commands type text when mode is off", None, "x" + start, [1, 1])
        self.key(6)  # Cmd+Z.
        self.vim_state("The ordinary Undo shortcut restores the fixture", None, start)

        self.settings()
        self.reveal_vim_setting("Vim mode")
        self.wait_target("settings.vim.enabled", focused=True)
        self.key(49, "none")
        self.close_settings()
        self.focus_vim_source()
        self.vim_state("Enabling Vim starts the focused source in Normal mode", "normal", start)
        self.wait_target("status.vim_mode")
        normal_badge_width = self.snapshot()["targets"]["status.vim_mode"]["width"]
        if self.capture_review:
            self.capture_viewport("main")

        self.vim_keys("gg02w")
        self.vim_state("A counted word motion moves two words without editing", "normal", start, [8, 8])
        self.vim_keys("0d2w")
        deleted = "three\nécole beta\ntail\n"
        self.vim_state("The counted delete removes two words in one edit", "normal", deleted, [0, 0])
        self.vim_keys("u")
        self.vim_state("Vim Undo restores the whole deletion", "normal", start)
        self.key(15, "ctrl")  # Ctrl+R, Vim redo.
        self.vim_state("Vim Redo reapplies the whole deletion", "normal", deleted)
        self.vim_keys("u")
        self.vim_state("Undo returns to the starting contents for Visual mode", "normal", start)

        self.vim_keys("gg0vll")
        self.wait(
            "Visual mode selects three characters including the active endpoint",
            lambda d: d["vim_mode"] == "visual"
            and d["source_fingerprint"] == fingerprint(start)
            and sorted(d["cursor"]) == [0, 3],
        )
        self.vim_keys("y")
        self.vim_state("Yank returns to Normal without editing", "normal", start)
        self.vim_keys("gg0P")
        self.vim_state("Put inserts the yanked selection before the caret", "normal", "one" + start)
        self.vim_keys("u")
        self.vim_state("Undo restores the fixture after put", "normal", start)
        self.vim_keys("V")
        self.vim_state("Shift+V enters linewise Visual mode", "visual_line", start)
        self.key(53, "none")  # Escape.
        self.vim_state("Escape leaves linewise Visual mode", "normal", start)

        self.vim_keys("gg0i")
        self.vim_state("i enters Insert mode without inserting its command letter", "insert", start, [0, 0])
        self.wait_target("status.vim_mode")
        insert_badge_width = self.snapshot()["targets"]["status.vim_mode"]["width"]
        if abs(normal_badge_width - insert_badge_width) > 0.1:
            raise AssertionError("The Vim mode badge changes width between Normal and Insert")
        if self.capture_review:
            self.capture_viewport("main")
        self.native("text", "λ🙂 ")
        inserted = "λ🙂 " + start
        self.vim_state("Insert accepts Unicode at a scalar-indexed caret", "insert", inserted, [3, 3])
        self.key(53, "none")
        self.vim_state("Escape returns to Normal and keeps inserted text", "normal", inserted)

        self.settings()
        self.reveal_vim_setting("Vim key bindings")
        bindings = "settings.vim.bindings"
        self.wait_target(bindings)
        if not self.snapshot()["targets"][bindings]["focused"]:
            self.wait_target("settings.vim.bindings.panel", focused=True)
            self.key(48, "none")  # Tab from the opened section into its editor.
        self.wait_target(bindings, focused=True)
        self.key(0)  # Cmd+A edits the binding draft.
        self.native("text", REMAPPINGS)
        self.wait_target("settings.vim.bindings.apply")
        self.click("settings.vim.bindings.apply")
        self.close_settings()
        self.focus_vim_source()
        self.check_vim_remaps(inserted)
        self.check_vim_panels(inserted)

        if path.read_bytes() != start.encode("utf-8"):
            raise AssertionError("The fixture changed on disk before explicit save")
        self.key(41, "shift")  # Colon.
        self.wait_target("vim.prompt", focused=True)
        self.native("text", "w")
        self.key(36, "none")
        self.wait(
            ":w writes the real fixture and returns to Normal",
            lambda d: d["vim_mode"] == "normal" and not d["dirty"]
            and path.read_bytes() == inserted.encode("utf-8"),
        )
        self.vim_keys("gg0i")
        self.vim_state("The next edit starts in Insert mode", "insert", inserted, [0, 0])
        self.native("text", "!")
        self.key(53, "none")
        saved = "!" + inserted
        self.vim_state("The second real edit is ready to save", "normal", saved)
        if path.read_bytes() != inserted.encode("utf-8"):
            raise AssertionError("Auto-save wrote the second edit before Cmd+S")
        self.key(1)  # Cmd+S still reaches the app's Save command in Normal mode.
        self.wait(
            "Cmd+S writes the next edit while Vim is enabled",
            lambda d: d["vim_mode"] == "normal" and not d["dirty"]
            and path.read_bytes() == saved.encode("utf-8"),
        )

        self.key(12)  # Cmd+Q persists the private settings through normal quit.
        self.relaunch_after_quit()
        self.wait("Relaunch restores the named fixture", lambda d: d["path"] == str(path))
        self.focus_vim_source()
        self.vim_state("Relaunch restores the enabled Vim preference", "normal", saved)
        self.check_vim_remaps(saved)

        self.settings()
        self.reveal_vim_setting("Vim mode")
        self.wait_target("settings.vim.enabled", focused=True)
        self.key(49, "none")
        self.close_settings()
        self.focus_vim_source()
        self.vim_state("Disabling Vim returns to ordinary editor input", None, saved)
        self.key(126)  # Cmd+Up.
        self.vim_keys("x")
        self.vim_state("An ordinary x inserts text again", None, "x" + saved, [1, 1])
        self.key(6)  # Cmd+Z.
        self.vim_state("Undo leaves the restored fixture unchanged", None, saved)
        if path.read_bytes() != saved.encode("utf-8"):
            raise AssertionError("Toggling Vim changed the saved fixture")
