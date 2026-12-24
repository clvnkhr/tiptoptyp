"""Exercise Markdown through the real editor, PDF preview and Settings."""

from base64 import b64decode
import shutil
import subprocess
from desktop_ui_keys import Key


MARKDOWN_JOURNEYS = ("markdown_preview",)
SOURCE = """# Markdown preview fixture

**A distinctive default phrase**

| Name | Value |
| ---- | ----- |
| Test | Value |

![Local chart](assets/chart.png)
"""
IMAGE = b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAkAAAAHCAIAAABV+fA3AAAAEUlEQVR4nGMQyevBhRiGiBwA"
    "VFdCc3MZw60AAAAASUVORK5CYII="
)
CUSTOM_PREAMBLE = "#let render-markdown(body) = [Custom preamble marker #body]"


def prepare_markdown_fixture(directory):
    path = directory / "docs" / "journey.md"
    chart = path.parent / "assets" / "chart.png"
    chart.parent.mkdir(parents=True)
    path.write_text(SOURCE, encoding="utf-8")
    chart.write_bytes(IMAGE)
    return path


class MarkdownJourneys:
    def markdown_preview(self):
        from desktop_ui_journeys import fingerprint

        for tool in ("pdftotext", "pdfimages"):
            if not shutil.which(tool):
                raise RuntimeError(f"the Markdown journey requires Poppler's {tool} on PATH")

        path = self.directory / "docs" / "journey.md"
        start = self.wait("Markdown source opens", lambda d: (
            d["document_kind"] == "Markdown" and d["path"] == str(path)
        ))["document"]
        destination = path.with_suffix(".pdf")
        tab = start["active_tab_id"]
        if start["view_mode"] != "Split":
            self.key(Key.DIGIT_3)

        def owns_source(document, source):
            return (tab is not None and document["tabs"] == start["tabs"]
                    and document["document_kind"] == "Markdown"
                    and document["active_tab_id"] == document["preview_tab_id"] == tab
                    and document["path"] == document["preview_path"] == str(path)
                    and document["source_fingerprint"] == fingerprint(source)
                    and document["dirty"] == (source != SOURCE))

        def ready(document, source, newer_than=None):
            render = document.get("pdfium_render") or {}
            revision = render.get("revision")
            return (owns_source(document, source) and document["preview_backend"] == "PDFium"
                    and document["preview_pdfium_ready"] and document["preview_pages"] == 1
                    and not document["compile_indicator_spinning"]
                    and revision is not None and revision != newer_than
                    and revision == render.get("active_revision") and render["resident_count"] > 0)

        def live_preview(source, newer_than=None):
            result = self.wait("fresh Markdown PDFium page for the same source tab",
                               lambda d: ready(d, source, newer_than), timeout=90)
            return result["document"]["pdfium_render"]["revision"]

        def export_pdf(source, expected_text, previous=None, styled=True):
            self.wait_target("build.preview")
            self.click("build.preview")
            self.wait("export writes the current Markdown PDF", lambda d: (
                owns_source(d, source) and d["pdf_output_state"] == "Saved"
                and not d["pdf_output_pending"] and str(d["pdf_output_revision"]) == d["revision"]
                and destination.is_file() and destination.read_bytes() != previous), timeout=90)
            output = " ".join(subprocess.check_output(
                ["pdftotext", str(destination), "-"], encoding="utf-8", timeout=10,
            ).split())
            if expected_text not in output:
                raise AssertionError("exported PDF is missing expected Markdown text")
            if styled:
                if "Markdown preview fixture" not in output or "**" in output or "Custom preamble marker" in output:
                    raise AssertionError("export did not use the default Markdown renderer")
                images = subprocess.check_output(
                    ["pdfimages", "-list", str(destination)], encoding="utf-8", timeout=10,
                )
                if not any(line.split()[2:5] == ["image", "9", "7"] for line in images.splitlines()):
                    raise AssertionError("exported PDF does not embed the relative Markdown image")
            return destination.read_bytes()

        if start["auto_save"]:
            self.tex_settings([('"auto_save": true', '"auto_save": false')])
        initial_revision = live_preview(SOURCE)
        if destination.exists():
            raise AssertionError("automatic Markdown preview created an adjacent PDF")

        edited = SOURCE.replace("A distinctive default phrase", "An unsaved Markdown change")
        self.click("editor.source")
        self.key(Key.A)
        self.paste_source(edited)
        live_preview(edited, initial_revision)
        if destination.exists() or path.read_bytes() != SOURCE.encode():
            raise AssertionError("live Markdown compilation wrote the source or public PDF")
        default_pdf = export_pdf(edited, "An unsaved Markdown change")
        default_revision = live_preview(edited)

        self.settings()
        self.setting_section("Markdown preamble", "Markdown preamble")
        self.wait_target("settings.markdown.preamble")
        self.click("settings.markdown.preamble")
        self.wait_target("settings.markdown.preamble", focused=True)
        self.key(Key.A)
        self.paste_source(CUSTOM_PREAMBLE, lambda: self.wait("custom Markdown preamble applies",
                          lambda d: d["markdown_preamble_fingerprint"] == fingerprint(CUSTOM_PREAMBLE)))
        self.close_settings()
        live_preview(edited, default_revision)
        if destination.read_bytes() != default_pdf:
            raise AssertionError("changing the Markdown preamble overwrote a public PDF")
        custom_pdf = export_pdf(edited, "Custom preamble marker", default_pdf, styled=False)
        custom_revision = live_preview(edited)

        self.settings()
        self.setting_section("Markdown preamble", "Markdown preamble")
        self.wait_target("settings.markdown.reset")
        self.click("settings.markdown.reset")
        self.wait("reset restores the original Markdown preamble",
                  lambda d: d["markdown_preamble_fingerprint"] == start["markdown_preamble_fingerprint"])
        self.close_settings()
        live_preview(edited, custom_revision)
        export_pdf(edited, "An unsaved Markdown change", custom_pdf)
        self.stable_state(lambda d: ready(d, edited, custom_revision))
        if path.read_bytes() != SOURCE.encode() or (path.parent / "assets" / "chart.png").read_bytes() != IMAGE:
            raise AssertionError("the Markdown journey changed a source file or asset on disk")
        self.record("markdown.preview", unsaved_source=True, relative_image=True,
                    preamble_edit=True, preamble_reset=True, pdf_export=True)
