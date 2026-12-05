"""Quit through AppKit, then reopen using the same private settings store."""

import time

from desktop_ui_journeys import fingerprint
from desktop_ui_tex_journeys import native_button_ready, native_path_entry_ready


class WindowRestoreJourney:
    def wait_restore_observation(self, description, command, accepts, *arguments):
        deadline = time.monotonic() + 12
        while time.monotonic() < deadline:
            try:
                receipt = self.native(command, *arguments)
            except RuntimeError as error:
                # AppKit can briefly lose an AX target while its alive PID
                # attaches a dialog or a newly relaunched window.
                if self.process.poll() is not None or 'target process is not running' not in str(error):
                    raise
            else:
                if accepts(receipt):
                    return receipt
            time.sleep(0.05)
        raise AssertionError('timed out: ' + description)

    def wait_restore_windows(self, description, accepts):
        return self.wait_restore_observation(
            description, 'windows', lambda receipt: accepts(receipt['windows']),
        )['windows']

    def raise_window_owner(self, title, viewport):
        self.native("raise", title)
        self.wait_restore_windows("native window focused: " + title, lambda windows:
                                  any(window["AXTitle"] == title and window.get("AXFocused")
                                      for window in windows))
        return self.snapshot(viewport)["document"]

    def set_window_theme(self, scope, choice, expected):
        self.palette_open()
        self.palette_query("Window Theme")
        self.key(36, "none")
        self.wait("Window Theme opens for the active window", lambda d: d["window_theme_visible"])
        self.wait_restore_windows("Window Theme has native focus", lambda windows:
                                  any(window["AXTitle"] == "Window Theme" and window.get("AXFocused")
                                      for window in windows))
        option = f"window_theme.{scope}.{choice}"
        if scope == "workspace":
            self.activate_theme_control("window_theme.scope.workspace")
        self.activate_theme_control(option)
        self.wait("the selected theme is applied to the active window", lambda d:
                  d["active_color_theme"] == expected)
        if self.capture_review and scope == "workspace":
            self.capture_viewport("window-theme")
        self.key(53, "none")
        self.wait("the theme picker closes", lambda d: not d["window_theme_visible"])

    def activate_theme_control(self, name):
        self.wait_target(name)
        for _ in range(12):
            target = self.snapshot()["targets"].get(name)
            if target and target.get("focused"):
                self.key(49, "none")
                return
            self.key(48, "none")
        raise AssertionError("Theme control was unreachable by Tab: " + name)

    def window_restore(self):
        self.multiple_windows = True
        first = self.snapshot()["document"]
        active = self.directory / "restore-notes.txt"
        preview_file = self.directory / "restore-preview.typ"
        preview = str(preview_file)
        self.tex_settings([('"auto_save": true', '"auto_save": false')])
        self.wait("autosave is off for the discard check", lambda d: not d["auto_save"])
        if not self.snapshot(first["viewport"])["document"]["explorer_visible"]:
            self.key(18)
        preview_row = "explorer.file." + preview_file.name
        self.wait_target(preview_row)
        self.double_click(preview_row)
        self.wait("Explorer opens the preview source in the first window", lambda d:
                  d["path"] == preview and d["tabs"] == 2)
        self.key(48, "ctrl+shift")
        self.wait("the first window owns both documents and the original preview", lambda d:
                  d["tabs"] == 2 and d["path"] == str(active) and d["preview_path"] == preview)
        light = ("tiptop-light", "Tiptop Light")
        dark = ("tiptop-dark", "Tiptop Dark")
        workspace_theme, window_theme = (light, dark) if first["dark"] else (dark, light)
        self.set_window_theme("workspace", *workspace_theme)

        second = self.directory / "restore-second.txt"
        saved = "Window two, saved document.\n"
        second.write_text(saved)
        self.raise_window_owner(active.name + " — tiptoptyp", first["viewport"])
        self.key(31, "cmd+alt")
        self.wait_restore_observation('Open in New Window dialog', 'ax-button-title',
                                      lambda receipt: native_button_ready(receipt, 'Open', False), 'Open')
        self.key(5, "cmd+shift")
        self.wait_restore_observation('Go-to-Folder path entry', 'ax-dialog-state', native_path_entry_ready)
        self.key(0)
        self.native("text", str(second))
        self.key(36, "none")
        self.wait_restore_observation('file is ready to open', 'ax-button-title',
                                      lambda receipt: native_button_ready(receipt, 'Open', True), 'Open')
        self.native("ax-press-title", "Open")
        second_saved_title = second.name + " — tiptoptyp"
        opened = self.wait("the file opens in a new document window", lambda d:
                           d["viewport"] != first["viewport"] and d["path"] == str(second))["document"]
        secondary = opened["viewport"]
        opened = self.raise_window_owner(second_saved_title, secondary)
        if opened["path"] != str(second) or opened["tabs"] != 1:
            raise AssertionError("the requested file opened in the wrong window")
        self.wait("the new window inherits its workspace theme", lambda d:
                  d["viewport"] == secondary and d["active_color_theme"] == workspace_theme[1])
        self.set_window_theme("window", *window_theme)
        self.raise_window_owner(active.name + " — tiptoptyp", first["viewport"])
        self.wait("the first window keeps its workspace theme", lambda d:
                  d["viewport"] == first["viewport"] and d["active_color_theme"] == workspace_theme[1])
        if self.capture_review:
            self.capture_viewport("main")
        self.raise_window_owner(second_saved_title, secondary)
        self.wait_target("editor.source")
        self.click("editor.source")
        self.wait("the second document editor has keyboard focus", lambda d:
                  d["viewport"] == secondary and d["editor_keyboard_focused"])
        draft = saved + "Abandoned quit-test edit.\n"
        self.key(0)
        self.paste_source(draft)
        self.wait("the second window owns the dirty draft", lambda d:
                  d["viewport"] == secondary and d["dirty"]
                  and d["source_fingerprint"] == fingerprint(draft))

        self.key(12)
        self.wait("Quit asks about the unsaved draft", lambda d: d["modal_open"] and d["dirty"])
        self.wait_target("modal.cancel")
        self.click("modal.cancel", require_hover=True)
        canceled = self.wait("cancel preserves the draft in the second window", lambda d:
                             d["viewport"] == secondary and d["focused"]
                             and not d["modal_open"] and d["tabs"] == 1 and d["dirty"])
        focused = self.wait_restore_windows("the second native window has focus after cancel",
                                           lambda windows: any(window.get("AXFocused") for window in windows))
        second_title = next(window["AXTitle"] for window in focused if window.get("AXFocused"))
        first_document = self.raise_window_owner(active.name + " — tiptoptyp", first["viewport"])
        if first_document["path"] != str(active) or first_document["tabs"] != 2:
            raise AssertionError("canceling Quit changed the first window")
        second_document = self.raise_window_owner(second_title, canceled["document"]["viewport"])
        if not second_document["dirty"] or second_document["source_fingerprint"] != fingerprint(draft):
            raise AssertionError("canceling Quit changed the second window's draft")

        self.key(12)
        self.wait("a new Quit asks again", lambda d: d["modal_open"])
        self.wait_target("modal.discard")
        self.click("modal.discard", require_hover=True)
        self.relaunch_after_quit()

        # Restore promotes the window that focused Quit to the root viewport.
        # Read both fresh owners because the documents now occupy opposite viewports.
        expected = {
            str(second): (first["viewport"], 1, None, window_theme[1]),
            str(active): (secondary, 2, preview, workspace_theme[1]),
        }
        expected_titles = {path.rsplit("/", 1)[1] + " — tiptoptyp" for path in expected}
        self.wait_restore_windows("both previously open native windows return", lambda windows:
                                  expected_titles == {window["AXTitle"] for window in windows
                                                      if window["AXTitle"].endswith(" — tiptoptyp")})
        for path, (viewport, tabs, preview_path, theme) in expected.items():
            title = path.rsplit("/", 1)[1] + " — tiptoptyp"
            document = self.raise_window_owner(title, viewport)
            if document["path"] != path or document["tabs"] != tabs:
                raise AssertionError("restored window has the wrong active file or tabs: " + title)
            if document["active_color_theme"] != theme:
                raise AssertionError("restored window has the wrong theme: " + title)
            if self.capture_review and viewport == first["viewport"]:
                self.capture_viewport("main")
            if path == str(second) and (document["source_fingerprint"] != fingerprint(saved)
                    or document["dirty"] or second.read_text() != saved):
                raise AssertionError("relaunch did not reopen the saved second document")
            if preview_path is not None and (document["preview_path"] != preview_path
                    or document["tab_order"] != [document["active_tab_id"], document["preview_tab_id"]]):
                raise AssertionError("restored window has the wrong preview or tab order: " + title)
        self.record("window_restore.relaunch", restored_windows=2, canceled_quit_preserved_draft=True,
                    discarded_draft_excluded=True, ordered_saved_tabs_restored=True,
                    window_and_workspace_themes_restored=True)
