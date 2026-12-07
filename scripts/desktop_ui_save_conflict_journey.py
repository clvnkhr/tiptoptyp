"""Review a dirty local save against a real external file change."""

from desktop_ui_journeys import fingerprint

SOURCE = "Opening line.\nEditor paragraph.\nBetween changes.\nDisk paragraph.\nClosing line.\n"
FILENAME = "save-conflict.txt"


def prepare_save_conflict_fixture(directory):
    path = directory / FILENAME
    path.write_text(SOURCE, encoding="utf-8")
    return path


class SaveConflictJourney:
    def save_conflict(self):
        path = self.directory / FILENAME
        before = self.source_is(SOURCE)["document"]

        self.settings()
        self.key(3)  # Cmd+F in Settings.
        self.wait_target("settings.search", focused=True)
        self.native("text", "Auto-save")
        self.wait_target("settings.result.Auto-save")
        self.key(36, "none")
        settings = self.wait(
            "Auto-save control is focused", lambda d: d["settings_highlight"] == "Auto-save"
        )["document"]
        if settings["auto_save"]:
            self.key(49, "none")
        self.wait("Auto-save is off for guarded writes", lambda d: not d["auto_save"])
        self.close_settings()

        def matches(document, editor, disk, *, dirty, modal):
            return (
                document["path"] == str(path)
                and document["active_tab_id"] == before["active_tab_id"]
                and document["tabs"] == before["tabs"]
                and document["source_fingerprint"] == fingerprint(editor)
                and document["dirty"] is dirty
                and document["modal_open"] is modal
                and path.read_bytes() == disk.encode("utf-8")
            )

        def replace_source(source):
            self.focus_document_window()
            self.click("editor.source")
            self.wait_target("editor.source", focused=True)
            self.key(0)
            self.paste_source(source)

        def review(editor, disk):
            self.key(1)  # Cmd+S.
            self.wait(
                "Save opens the disk comparison and leaves both versions intact",
                lambda d: matches(d, editor, disk, dirty=True, modal=True),
            )
            for action in ("use_disk", "keep_editor", "edit", "save_merge", "cancel"):
                self.wait_target("save_conflict." + action)

        editor = SOURCE.replace("Editor paragraph.", "Local revision.")
        disk = SOURCE.replace("Disk paragraph.", "External revision.")
        replace_source(editor)
        self.wait(
            "Editor changes are unsaved",
            lambda d: matches(d, editor, SOURCE, dirty=True, modal=False),
        )
        path.write_text(disk, encoding="utf-8")
        review(editor, disk)
        self.key(53, "none")  # Escape cancels without saving either side.
        self.wait(
            "Escape retains the draft and the external file",
            lambda d: matches(d, editor, disk, dirty=True, modal=False),
        )

        self.focus_document_window()
        review(editor, disk)
        self.click("save_conflict.use_disk")
        self.wait(
            "Use Disk Version loads the external text as the clean baseline",
            lambda d: matches(d, disk, disk, dirty=False, modal=False),
        )

        disk = disk.replace("External revision.", "Another change on disk.")
        path.write_text(disk, encoding="utf-8")
        self.wait(
            "A clean editor reloads the changed file without a conflict dialog",
            lambda d: matches(d, disk, disk, dirty=False, modal=False),
        )

        editor = disk.replace("Editor paragraph.", "Edited again.")
        newer_disk = disk.replace("Closing line.", "New closing line.")
        merged = editor.replace("Closing line.", "New closing line.")
        replace_source(editor)
        self.wait(
            "The next local revision is unsaved",
            lambda d: matches(d, editor, disk, dirty=True, modal=False),
        )
        path.write_text(newer_disk, encoding="utf-8")
        review(editor, newer_disk)
        self.click("save_conflict.edit")
        self.wait_target("save_conflict.editor", focused=True)
        self.key(126)  # Cmd+Up moves to the beginning of the merge draft.
        self.native("text", "Reviewed: ")
        self.wait_target("save_conflict.save_merge")
        self.click("save_conflict.save_merge")
        reviewed = "Reviewed: " + merged
        self.wait(
            "Saving the edited merge preserves both changes and the manual edit",
            lambda d: matches(d, reviewed, reviewed, dirty=False, modal=False),
        )
        self.record(
            "file.save_conflict",
            canceled_with_both_versions_intact=True,
            took_disk_version=True,
            saved_edited_merge=fingerprint(reviewed),
        )
