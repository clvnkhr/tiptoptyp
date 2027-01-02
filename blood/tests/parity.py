"""Generate the Rust/Blood user-facing inventory and fail on unreviewed drift.

No compiler, desktop access, credentials, shelling out or imports from the Rust
UI test runner. This checks the inventory and references, not runtime behavior.
"""
import argparse
import ast
import json
from collections import Counter
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[2]
BASELINE = "c33d36b4870e764fd4134fd8bc44c0e3035bf838"
# The reference bundle is frozen. Keep its names out of the editor's CLI.
SCENE_REPLACEMENTS = {"rename-dialog": "rename-inline"}


def read(path):
    return (ROOT / path).read_text()


def rust(module):
    return read(f"src/{module}.rs")


def blood(module):
    # Tests can occur between declarations. Remove just their top-level
    # blocks, leaving production code below them available to the inventory.
    text = read(f"blood/{module}.blood")
    code, removed = re.subn(r'(?ms)^test "[^\n]*\{.*?^}\s*$', '', text)
    assert removed == len(re.findall(r'^test "', text, re.M)), module
    return code


def names(value):
    return value.split() if value != "-" else []


def table(out, header):
    out.extend(["", "| " + " | ".join(header) + " |", "|" + "---|" * len(header)])


def row(out, *cells):
    out.append("| " + " | ".join(str(s).replace("|", r"\|").replace("\n", " ") for s in cells) + " |")


def ref(path, label):
    assert (ROOT / path).is_file(), path
    return f"[{label}](../{path})"


def modules(keys):
    return ", ".join(ref(f"blood/{m}.blood", m) for m in names(keys)) or "—"


def checks(keys):
    return ", ".join(ref(f"blood/tests/{m}.py", m) for m in names(keys)) or "—"


def journeys():
    """Expand the Rust runner's explicit tuples without importing it."""
    assignments = {}
    for path in [*sorted((ROOT / "scripts").glob("desktop_ui*.py")), ROOT / "scripts/test-desktop-ui.py"]:
        for stmt in ast.parse(path.read_text()).body:
            if isinstance(stmt, ast.Assign) and isinstance(stmt.targets[0], ast.Name):
                key = stmt.targets[0].id
                if key.endswith("_JOURNEYS") or key == "JOURNEY_NAMES":
                    assignments[key] = stmt.value

    def unpack(node):
        if isinstance(node, ast.Starred):
            return unpack(node.value)
        if isinstance(node, ast.Name):
            return unpack(assignments[node.id])
        if isinstance(node, (ast.Set, ast.List, ast.Tuple)):
            return [s for item in node.elts for s in unpack(item)]
        if isinstance(node, ast.Constant) and isinstance(node.value, str):
            return [node.value]
        raise ValueError(ast.dump(node))

    return set(unpack(assignments["JOURNEY_NAMES"])) - {"all", "tex"}


def shortcuts():
    text = rust("shortcuts")
    application = text.split("const APPLICATION:", 1)[1].split("];", 1)[0]
    application = re.findall(r"Self::(\w+)", application)
    identifiers = text.split("const fn id(self)", 1)[1].split("fn from_id", 1)[0]
    keys = dict(re.findall(r'Self::(\w+) => "([^"]+)"', identifiers))
    result = {keys[name]: "App" for name in application}
    for name in ("AcceptDialog", "CancelDialog", "BackDialog"):
        result[keys[name]] = "Dialog"
    result[keys["QuickFixMath"]] = "Quick Fix"
    active = re.findall(r"Self::(\w+)", rust("tex/autofix").split("const ALL:", 1)[1].split("];", 1)[0])
    rules = dict(re.findall(r'Rule::(\w+) => \("([^"]+)"', text))
    for name in active:
        result[rules[name]] = "Quick Fix"
    # The declared slot table reserves 12 math slots. ALL exposes only MATH.
    for group, scope in (("OPTIONS", "Quick Fix"), ("MATH_OPTIONS", "Math")):
        slots = text.split(f"const {group}:", 1)[1].split("];", 1)[0]
        count = int(re.search(r"const " + ("MATH" if scope == "Math" else "ALL") + r": \[Self; (\d+)\]", text)[1])
        selected = re.findall(r'\("([^"]+)",', slots)[:count]
        assert len(selected) == count
        result.update({name: scope for name in selected})
    assert len(result) == len(application) + 3 + 1 + len(active) + 12 + 7
    return result


def fields(module, name):
    pattern = r"pub(?:\(crate\))? struct " + name + r" \{(.*?)\n\}"
    struct = re.search(pattern, rust(module), re.S)[1]
    keys = re.findall(r"^\s+pub(?:\(crate\))?\s+(\w+):", struct, re.M)
    assert keys, (module, name)
    return keys


# Map behavior rather than literal occurrences in the settings form.
SETTINGS = """
themes|interface_theme light_theme dark_theme workspace_themes
theme_transform|theme_invert theme_hue_shift_degrees theme_colors
backdrop|window_background
reveal|source_reveal_animation
paper|preview_reveal_animation document_theme dark_images comfy_background comfy_text preview_zoom_snapshot preview_source_trigger
effect_options|editor_effects
process|preview_preference
review|git_diff_style
text_area|line_wrap line_numbers indent_spaces
vim_input|vim_mode vim_key_bindings
parking|park_inactive_windows park_inactive_after_ms
structure_view|indentation_guides indentation_guide_character
bracket_settings|rainbow_brackets
decoration|highlight_local_uses
emphasis|highlight_rules
Removed|english_grammar harper_ignore_capitalized_names harper_rule_overrides
library|snippets snippet_presets
templates|templates
writing_rules|writing_language harper_dictionary tex_prose_rules
labels|tex_label_prefixes
inline_hints|tex_number_hint_placement tex_inline_hints
ltex|ltex
handwriting|handwriting
sticky|sticky_context_rows
editing|auto_pair_delimiters ascii_punctuation
equations|format_after_math_conversion
directives|comment_controls
autofix|autofix
actions|autofix_on_manual_save autofix_on_autosave auto_save auto_save_delay_ms
ltex_autofix|autofix_ltex ltex_autofix_rules
bib_format|bibliography
citation|citation_canonical_keys citation_key_pattern
mitex_document|mitex_auto_enable mitex_version
interaction|source_preview_trigger
preview_follow|preview_follow_edits tex_preview_follow_edits
source_tip|hover_delay_ms
screen|ui_scale_percent
typography|ui_font_monospace ui_font_path ui_font_family ui_font_face_index ui_font_weight code_font_path code_font_family code_font_face_index code_font_weight
controls|titlebar_menus fixed_tab_width toolbar_style compact_layout_controls
layout|independent_main_dividers
status|floating_status_history floating_status status_input
settings|shortcut_overrides
typst_styles|typst_overrides
overleaf|overleaf_projects detached_overleaf_copies overleaf_storage
projects|recent_workspaces last_opened_files
build|typst tex
markdown|markdown_preamble
language|tinymist
protocol|tinymist_configuration
latexdiff|latexdiff
shelf_order|explorer_order
unicode|unicode_warnings
reading|preview_reading_mode
Deferred|liquid_cache_directory liquid_threads liquid_input
"""

TEX = """
build|build_enabled build_engine only_cached synctex tectonic
tex_system|build_driver bibliography_enabled system_command latexmk bibtex biber
tex_warnings|show_underfull_box_warnings
language|texlab_enabled texlab badness
completions|completion
source_tip|hover
diagnostics|diagnostics lint texlab_ignored_codes badness_ignored_codes
formatting|formatter tex_fmt
format_text|preserve_line_breaks align_ampersands
tex_align|align_first_column_limit align_row_breaks
protocol|texlab_configuration badness_configuration
embedded_tex|embedded_diagnostics embedded_formatting
"""

NESTED = """
window_background window_background Settings backdrop
source_reveal_animation,preview_reveal_animation settings RevealAnimation reveal
theme_colors theme_transform ThemeColorAdjustments theme_transform
editor_effects settings EditorEffectSettings effect_options
editor_effects.actions settings EditorActionEffects effect_options
editor_effects.actions.* settings ActionEffectSettings effect_options
handwriting settings HandwritingSettings handwriting
tex_inline_hints settings TexInlineHintSettings inline_hints
floating_status settings FloatingStatus status
overleaf_storage settings OverleafStoragePreference overleaf
ltex ltex/settings LtexSettings ltex_settings
typst,tinymist,tex.tectonic,tex.texlab,tex.badness,tex.tex_fmt settings ToolPreference tool_settings
*.command,tex.system_command tool_command CommandCustomization tool_settings
tex.latexmk,tex.bibtex,tex.biber tex/settings SystemTool tool_settings
bibliography citation_import/bibtex EditorSettings bib_format
comment_controls comment_controls Settings directives
autofix tex/autofix Settings fix_rules
rainbow_brackets rainbow RainbowBrackets bracket_settings
highlight_rules[] editor_decoration HighlightRule emphasis
snippets[],snippet_presets[] snippets Snippet snippets
templates[] document_templates Template templates
tex_prose_rules writing/prose_rules TexProseRules writing_rules
typst_overrides syntax_theme TypstOverrideThemes typst_styles
"""


def mapping(text):
    result = {}
    for line in text.strip().splitlines():
        path, keys = line.split("|")
        for key in keys.split():
            assert key not in result, key
            result[key] = path
    return result


def inventory_settings(out):
    form = set(re.findall(r'setting\("[^"]+",\s*"([^"]+)"', blood("preference_fields")))
    out.extend(["", "## Profile fields", "",
                "Each reference is a place to inspect behavior. A form entry can be inert. "
                "Some controls use separate pickers, generated font keys or a JSON editor. "
                "The two builds keep separate profiles. This inventory does not promise byte-for-byte migration."])
    for source, struct, prefix, entries in (("settings", "AppSettings", "", SETTINGS),
                                            ("tex/settings", "TexSettings", "tex.", TEX)):
        keys = fields(source, struct)
        routes = mapping(entries)
        assert set(routes) == set(keys), set(routes) ^ set(keys)
        table(out, [f"{ref('src/'+source+'.rs', struct)} · {len(keys)}", "Form field", "Blood route or gap"])
        for key in keys:
            path = routes[key]
            name = prefix + key
            anchor = "Direct" if name in form else "Group" if any(s.startswith(name + ".") for s in form) else "—"
            row(out, f"`{name}`", anchor, modules(path) if path not in ("Form only", "Deferred", "Removed", "—") else path)
    out.extend(["", "### Nested records", "", "Repeated fields share a row. An asterisk denotes each applicable parent."])
    table(out, ["Parent keys", "Rust type", "Fields", "Blood entry point"])
    for line in NESTED.strip().splitlines():
        keys, source, struct, module = line.split()
        row(out, ", ".join(f"`{key}`" for key in keys.split(",")), ref(f"src/{source}.rs", struct),
            ", ".join(f"`{key}`" for key in fields(source, struct)), modules(module))


TARGETS = """
bracket_settings|rainbow_brackets
settings_form|appearance light_theme dark_theme invert_colors hue_shift theme_colors page_theme dark_images wrap_lines indentation_guides local_use_highlights line_numbers sticky_context_rows auto_pair_delimiters indentation ascii_punctuation git_diff_style auto_save auto_save_delay park_inactive_windows park_inactive_after_ms interface_scale floating_status_history status_input fixed_tab_width preview_jump hover_delay preview_backend preview_zoom_snapshot preview_follow_edits tex_preview_follow_edits
syntax_editor|typst_syntax
preference_fields|source_reveal_animation preview_reveal_animation vim_mode vim_key_bindings text_highlights tex_prose_rules handwriting mitex_dollars auto_format_math ui_font_weight code_font_weight tex_services tex_number_hints tex_citation_summaries tex_label_counts tex_resolved_paths tex_label_prefixes tex_build_engine tex_formatter tex_diagnostics bibtex_editor texlab_configuration badness_configuration tinymist_configuration
effect_settings|editor_effects
settings_comments|comment_controls
ltex_controls|ltex
Removed|english_grammar harper_rules harper_capitalized_names
dictionary|harper_dictionary
autofix|autofix
library|snippets templates
preferences_ui|keyboard_shortcuts
font_menu|ui_font code_font
tool_editor|typst_compiler tinymist_language_server biber_options latexdiff_settings
biber_cache|biber_cache
markdown|markdown_preamble
package_page|browse_typst_packages
Deferred|liquid_grammar liquid_fix
unicode|unicode_warnings
controls|toolbar_style title_bar_menus compact_layout_controls
layout|independent_dividers
download_page|downloads
shelf_order|explorer_order
shortcut_editor|quick_fix_keys
embedded_tex|embedded_tex_tools
service_status|refresh_binary_status toolchain_status project_root ui_screenshots
"""

def inventory_palette(out):
    workspace = rust("app/palette_workspace")
    actions = rust("app/palette_actions")
    commands = rust("app/command_palette")
    catalog = blood("palette_catalog")
    rows = re.findall(r'palette_spec\("([^"]+)","([^"]+)","([^"]*)"(?:,"([^"]+)")?\)', catalog)
    specs = {key: (title, aliases.replace("\\\\", "\\"), route) for key, title, aliases, route in rows}
    assert len(specs) == len(rows)
    groups = {}
    # Check display strings and aliases against the Rust command metadata.
    for area, text, count in [("Workspace", workspace, 31), ("Panels and preview", commands, 7)]:
        part = text.split("fn metadata(self)", 1)[1].split("\n    }\n", 1)[0]
        checked = []
        for body in re.findall(r'=> \(\s*((?:r?"[^"]+",?\s*)+)\)', part):
            values = re.findall(r'"([^"]+)"', body)
            prefix = "workspace" if area == "Workspace" else values.pop(0)
            key = prefix + "." + values[0]
            assert specs[key][:2] == tuple(values[1:]), (key, specs[key], values)
            checked.append(key)
        assert len(set(checked)) == count, (area, len(set(checked)))
        groups[area] = checked

    refactors = dict(re.findall(r'Self::(\w+) => "(tex_refactor\.[^"]+)"', rust("app/tex_refactor")))
    aliases = dict(re.findall(r'Op::(\w+) =>\s*(?:\{\s*)?"([^"]+)"', actions.split("fn refactor_aliases", 1)[1].split("fn shortcut_aliases", 1)[0]))
    assert len(refactors) == len(aliases) == 12
    assert all(specs[item][1] == aliases[key] for key, item in refactors.items())
    groups["TeX refactor"] = list(refactors.values())
    math = commands.split("pub fn labels(self)", 1)[1].split("\n    }", 1)[0]
    groups["Math"] = []
    for label, target in re.findall(r'=> \(\s*"([^"]+)",\s*r?"[^"]+",\s*"([^"]+)"', math):
        key = "editor.convert_math." + target
        assert specs[key][0] == label
        groups["Math"].append(key)
    assert len(groups["Math"]) == 8
    assert set(specs) == {entry for ids in groups.values() for entry in ids}

    fixes = rust("tex/autofix")
    rule_ids = dict(re.findall(r'Self::(\w+) => "([^"]+)"', fixes.split("fn id(self)", 1)[1].split("fn label(self)", 1)[0]))
    explanations = dict(re.findall(r'Self::(\w+) =>\s*\{\s*"([^"]+)"', fixes.split("fn description(self)", 1)[1].split("\n    }", 1)[0]))
    descriptions = dict(re.findall(r'"([^"]+)"=>"([^"]+)"', catalog.split("fn fix_terms", 1)[1]))
    assert all(descriptions[key].endswith(explanations[name]) for name, key in rule_ids.items())
    rules = dict(re.findall(r'fix_rule\("([^"]+)","([^"]+)"', blood("fix_rules")))
    assert set(rule_ids.values()) == set(rules) == set(descriptions)
    groups["TeX autofix"] = ["tex_autofix." + key for key in rules]
    for key, label in rules.items():
        specs["tex_autofix." + key] = (label.replace("\\\\", "\\"), "", key)
    groups["Editor and application"] = ["editor.open_link", "application.quit"]
    for key in groups["Editor and application"]:
        assert key in blood("palette")
    specs["editor.open_link"] = ("Open link in browser", "", "")
    specs["application.quit"] = ("Quit tiptoptyp", "", "")

    identifiers = rust("shortcuts").split("const fn id(self)", 1)[1].split("fn from_id", 1)[0]
    keys = dict(re.findall(r'Self::(\w+) => "([^"]+)"', identifiers))
    words = actions.split("fn shortcut_aliases", 1)[1].split("fn editor_commands", 1)[0]
    expected = {keys[name]: value for names, value in re.findall(r'((?:A::\w+\s*\|?\s*)+)=>\s*(?:\{\s*)?"([^"]+)"', words)
                for name in re.findall(r'A::(\w+)', names)}
    aliases = {name: value for names, value in re.findall(r'((?:"[^"]+"\|?)+)=>"([^"]+)"', catalog.split("fn shortcut_terms", 1)[1].split("fn fix_terms", 1)[0])
               for name in re.findall(r'"([^"]+)"', names)}
    # Keep every Rust alias, plus the former title of Save PDF and terms
    # for the new renderer-independent one-shot action.
    additions = {
        "build.compile": expected["build.compile"] + " compile pdf",
        "build.refresh_preview": "manual render once update paused private without saving",
        "writing.slop": "editlens pangram slop detector AI editing prose writing highlight local llama",
        "edit.assistant": "ai ask prompt editor inline rewrite selection openai opencode lm studio",
    }
    assert aliases == expected | additions, aliases.items() ^ (expected | additions).items()

    out += ["", "## Additional command palette operations", "",
            f"{len(specs)} additional stable IDs in [Commands](../blood/palette.blood), plus the Settings destinations above. "
            f"The audit checks {len(expected)} shortcut aliases, the workspace and view metadata, "
            "refactor aliases, math labels and rule descriptions against Rust. "
            "It also verifies search terms for Compile PDF, Refresh preview only and Ask AI at cursor. "
            "The [palette tests](../blood/tests/palette.py) cover selected paths, file replacement, "
            "terminal focus, preview windows, Settings, direct conversions and one-rule fixes. "
            "The [Overleaf tests](../blood/tests/overleaf_detach.py) use disposable records and a local server. "
            "The folder and move captions also adapt to local projects."]
    table(out, ["Category", "Command ID", "Blood label"])
    for area, items in groups.items():
        for key in items:
            row(out, area, f"\x60{key}\x60", specs[key][0])
    row(out, "Liquid", "\x60editor.check_selection\x60, \x60editor.suggest_fix\x60", "Deferred")


def shortcut_defaults():
    text = rust("shortcuts")
    identifiers = text.split("const fn id(self)", 1)[1].split("fn from_id", 1)[0]
    ids = dict(re.findall(r'Self::(\w+) => "([^"]+)"', identifiers))
    spec = text.split("fn default_binding(", 1)[1].split("#[cfg(test)]", 1)[0]
    defaults = {}
    # Match the macOS-specific alternatives first. Unbound actions share arms.
    for name, operation, key, mods in re.findall(
            r"Action::(\w+)(?: if platform == ShortcutPlatform::MacOs)? => (?:\{\s*)?"
            r"ShortcutChord::(\w+)\(Key::(\w+)\)((?:\.\w+\(\))*)", spec):
        if name == "ToggleFullscreen":
            continue
        base = {"key_only": "", "control": "Ctrl+", "primary": "Primary+"}[operation]
        chord = base + ("Alt+" if ".alt" in mods else "") + ("Shift+" if ".shift" in mods else "")
        defaults.setdefault(ids[name], chord + key.removeprefix("Num"))
    for group in re.findall(r"((?:Action::\w+\s*(?:\|\s*)?)+)=> (?:\{\s*)?return None", spec):
        defaults.update({ids[name]: "" for name in re.findall(r"Action::(\w+)", group)})
    for name, modifiers in re.findall(
            r"Action::(\w+)(?: if platform == ShortcutPlatform::MacOs)? => ShortcutChord \{([^}]+)\}", spec):
        chord = "".join(label+"+" for field, label in (("primary", "Primary"), ("control", "Ctrl"),
                                                         ("alt", "Alt"), ("shift", "Shift"))
                        if field + ": true" in modifiers)
        defaults[ids[name]] = chord + re.search(r"Key::(\w+)", modifiers)[1]
    defaults.update(re.findall(r'\("(quick_fix.rule\.\w+)", egui::Key::(\w+)\)', text))
    keys = re.findall(r"egui::Key::(\w+)", text.split("const KEYS:", 1)[1].split("];", 1)[0])
    for group in ("OPTIONS", "MATH_OPTIONS"):
        rows = re.findall(r'\("([^"]+)",', text.split(f"const {group}:", 1)[1].split("];", 1)[0])
        defaults.update({k: v.removeprefix("Num") for k, v in zip(rows, keys, strict=True)})
    return defaults


def inventory_commands(out):
    app = {a: (group, title, k) for group, a, title, k in re.findall(
        r'command\("([^"]+)",\s*"([^"]+)",\s*"([^"]+)",\s*"([^"]*)"\)', blood("commands") + blood("shortcuts"))}
    for rule, label, key in re.findall(r'fix_rule\("([^"]+)","((?:[^"\\]|\\.)*)","([A-Z])",', blood("fix_rules")):
        app["quick_fix.rule." + rule.replace("-", "_")] = ("TeX Quick Fix", label.replace("\\\\", "\\"), key)
    assert 'command("Math and brackets","quick_fix.math.option_$i","Math conversion option $i","$i")' in blood("shortcuts")
    for i in range(1, 8):
        app[f"quick_fix.math.option_{i}"] = ("Math and brackets", f"Math conversion option {i}", str(i))
    active = shortcuts()
    defaults = shortcut_defaults()
    assert not active.keys() - defaults.keys(), active.keys() - defaults.keys()
    differences = [name for name, scope in active.items() if name not in app or app[name][2] != defaults[name]]
    assert not differences, differences
    out += ["", "## Shortcuts", "",
            f"{len(active)} active [Rust IDs](../src/shortcuts.rs). "
            "The Rust enum reserves twelve math slots and publishes seven. "
            "This table checks all registered IDs and defaults. [Shortcut tests](../blood/tests/shortcuts.py) "
            "read them from Settings and exercise assignment, collisions, dialog routing and Quick Fix. "
            "Source lists live in [commands](../blood/commands.blood) and [shortcuts](../blood/shortcuts.blood)."]
    table(out, ["Scope", "ID", "Blood action", "Rust (Mac)", "Blood default"])
    for action, scope in active.items():
        _, title, key = app[action]
        row(out, scope, f"`{action}`", title, f"`{defaults[action]}`" if defaults[action] else "—", f"`{key}`" if key else "—")
    out += ["", "Other Blood command IDs include actions that Rust exposes outside its shortcut registry.", "",
            ", ".join(f"`{s}`" for s in sorted(app.keys() - active.keys())) + "."]

    targets = re.findall(r'=> "([^"]+)"', rust("app").split("settings_targets! {", 1)[1].split("\n}", 1)[0])
    target_map = mapping(TARGETS)
    assert set(targets) == set(target_map), set(targets) ^ set(target_map)
    links = re.findall(r'destination\("([^"]+)","([^"]+)","([^"]+)"', blood("settings_links"))
    by_key = {key: (anchor, title) for key, anchor, title in links}
    def target_id(key):
        return "user_dictionary" if key == "harper_dictionary" else key
    assert set(by_key) == {target_id(k) for k in targets if target_map[k] not in ("Deferred", "Removed")} | {"auto_hide_scrollbars"}
    assert len({anchor for _, anchor, _ in links}) == len(links) == len(by_key)
    out += ["", "## Settings search destinations", "",
            f"{len(targets)} [Rust targets](../src/app.rs). "
            f"[Navigation checks](../blood/tests/settings_links.py) exercise {len(links)} IDs, "
            "display labels, Return, compact deep links and the Rust search phrases. "
            "Use `setting TARGET` in a private driver session to reveal a row without changing it."]
    table(out, ["Target", "Rust title", "Blood row", "Implementation"])
    for key in targets:
        name = target_map[key]
        anchor, title = by_key.get(target_id(key), ("—", "—"))
        row(out, f"`{key}`", title, f"`{anchor}`", name if name[0].isupper() else modules(name))

    inventory_palette(out)


def inventory_cli(out):
    scenes = re.findall(r'Self::\w+ => "([^"]+)"', rust("screenshot").split(
        "impl UiSnapshotScene {", 1)[1].split("pub const fn viewport_target", 1)[0])
    n = int(re.search(r"const ALL: \[Self; (\d+)\]", rust("screenshot"))[1])
    assert len(set(scenes)) == n
    mapped = set(re.findall(r'"([^"]+)"', blood("snapshot_setup").split("fn snapshot_menu", 1)[0]))
    supported = set(scenes) & mapped
    assert SCENE_REPLACEMENTS.keys() == set(scenes) - mapped, "Review changed reference scenes"
    assert set(SCENE_REPLACEMENTS.values()) <= mapped - supported
    out.extend(["", "## Test scenes and launch options", "",
                f"All {len(scenes)} [Rust scenes](../src/screenshot.rs) have a [Blood capture](../blood/snapshot_setup.blood). "
                f"{len(supported)} use the same name. The [comparison gallery](../blood/tests/reference_gallery.py) "
                "pairs the original Rename dialog with the in-place name editor. "
                "The [scene journey](../blood/tests/scene_inventory.py) runs real windows with private input."])
    table(out, ["Viewport scene", "Blood capture"])
    for name in sorted((set(scenes) | mapped) - set(SCENE_REPLACEMENTS.values())):
        if name in SCENE_REPLACEMENTS:
            row(out, f"`{name}`", f"Replaced by `{SCENE_REPLACEMENTS[name]}`")
        else:
            row(out, f"`{name}`", "Registered" if name in supported else "Additional")
    icons = re.findall(r'\b([A-Z][a-zA-Z]+),', rust("app/icons").split("ui_icons! {", 1)[1].split("}", 1)[0])
    samples = re.findall(r'\("([^"]+)","([^"]+)"\)', blood("snapshot_icons").split("fn Sheet.paint_symbols", 1)[0])
    assert len(set(icons)) == len(icons) == 48 and [name.replace(" ", "").lower() for name, _ in samples] == [i.lower() for i in icons]
    out.extend(["", "### Interface icons", "", "The [icon sheet](../blood/snapshot_icons.blood) renders the "
                "[reference inventory](../src/app/icons.rs) with Blood UI at 14 and 56 points. The final row "
                "shows both application icons at two sizes."])
    table(out, ["Rust icon", "Blood symbol"])
    for key, (_, glyph) in zip(icons, samples, strict=True):
        row(out, f"`{key}`", f"`{glyph}`")
    flags = set(re.findall(r'"(--[a-z-]+)', rust("launch").split("if !ui_capture_steps", 1)[0]))
    flags.update(("--check-settings", "--check-runtime", "--check-toolchain", "--version"))
    live = set(re.findall(r'"(--[a-z-]+)"', blood("main") + blood("capture_options")))
    assert {"--version", "--check-runtime", "--check-settings", "--check-toolchain"} <= live, "CLI entry point omitted"
    table(out, ["Rust launch option", "Blood parser"])
    for flag in sorted(flags):
        row(out, f"`{flag}`", "Recognized" if flag in live else "Missing")
    out.extend(["", "The [Blood CLI](../blood/CLI.md) also supports compile, drive, scenes and renderer selection.",
                "", "## Local tool reference", "",
                "The command form, diagnostic preset and offline reference are separate features."])
    table(out, ["Rust tool", "Blood reference", "Diagnostic presets"])
    ids = re.findall(r'Self::\w+ => "([^"]+)"', rust("tool_reference").split("fn key(self)", 1)[1].split("\n}", 1)[0])
    assert len(ids) == 15
    catalog = blood("guide_catalog")
    guides = set(re.findall(r'GuideTool \{ id:"([^"]+)"', catalog))
    assert guides == set(ids) - {"liquid", "harper"}
    levels = set(re.findall(r'p\.preset_row\([^,]+,"([^"]+)","[^"]+ rule presets"', blood("ltex_controls")))
    for key in ids:
        if key == "liquid":
            row(out, key, "Deferred", "Deferred")
        elif key == "harper":
            row(out, key, "Removed", "Removed")
        else:
            preset = "Available" if key.replace("-", "_") in levels else "—"
            part = catalog.split(f'"{key}"=>.Some(GuideContent {{', 1)[1].split("\n        }),", 1)[0]
            version = re.search(r'reviewed:"([^"]+)"', part)[1]
            links = part.count("GuideLink {")
            row(out, key, f"{version} · {part.count('GuideExample {')} examples · {links} {'link' if links == 1 else 'links'}", preset)


def inventory_grammars(out):
    data = json.loads(read("blood/resources/grammars.json"))
    languages = data["grammars"]
    # File lookup uses only the last suffix. The other aliases are useful
    # for language tags but can never replace the dedicated document modes.
    dedicated = {"tex", "ltx", "sty", "cls", "md", "markdown", "mdown", "svg", "bib", "json"}
    suffix = {ext.lower(): g["name"] for g in languages for ext in g["extensions"]
              if "." not in ext and ext.lower() not in dedicated}
    assert len(languages) == 75 and len(suffix) == 189 and sum(bool(g["first"]) for g in languages) == 19
    out.extend(["", "## Source grammars", "",
                "The [offline importer](../blood/grammar_data.py) reads the syntax data pinned by the Rust build. "
                "The [editor checks](../blood/tests/source_languages.py) exercise all 189 generic suffixes and 19 "
                "first-line recognizers. Dedicated document modes keep their own routing. The last definition of a "
                "suffix wins. The catalog also contains helpers used inside other languages."])
    table(out, ["Grammar or tag", "File suffixes after precedence", "First-line detection"])
    for grammar in sorted(languages, key=lambda g: g["name"].casefold()):
        name = grammar["name"]
        exts = sorted(k for k in suffix if suffix[k] == name)
        row(out, name, ", ".join(f"`{key}`" for key in exts) or "—", "Yes" if grammar["first"] else "—")


def assessment():
    """Keep the desktop runner and the written inventory on the same mapping."""
    lines = read("blood/tests/parity.tsv").splitlines()[1:]
    features = []
    by_journey = {}
    suites = set()
    for line in lines:
        if not line or line.startswith("#"):
            continue
        state, title, rust_file, code, test, journey, note = line.split("\t")
        assert state in ("Port", "Partial", "Gap", "Native", "Deferred", "Removed") and title and note
        if state in {"Port", "Native"}:
            assert names(test), title
        suites.update(names(test))
        features.append((state, title))
        for key in names(journey):
            assert key not in by_journey, key
            by_journey[key] = (state, title, test)
    reference = journeys()
    assert set(by_journey) == reference, set(by_journey) ^ reference
    _, _, tests = by_journey["settings_links"]
    by_journey["settings_links"] = ("Native", "Settings links and foreground browser activation", tests)
    return lines, features, by_journey, suites


def render():
    lines, features, by_journey, suites = assessment()
    counts = Counter(state for state, _ in features)
    guide = ["# Blood rewrite parity audit", "",
             f"Reference build [Rust {BASELINE[:7]}](https://github.com/clvnkhr/tiptoptyp/commit/{BASELINE}). "
             "The Rust tree stays frozen. Harper was retired from Blood. Liquid and model-assisted repairs are deferred at the user's request.",
             "", "## What still needs work", "",
             "Each row groups related behavior. A port means an implementation exists and has a test path. "
             "It does not certify that every detail matches. Partial rows name gaps or unresolved differences. "
             "Native rows need checks beyond hidden windows, fixtures or local devices. "
             "The counts have different scopes and should not be read as a completion percentage.", "",
             " · ".join(f"**{key}** {counts[key]}" for key in ("Port", "Partial", "Gap", "Native", "Deferred", "Removed")),
             "", "[Full inventory](blood-parity-inventory.md) covers shortcuts, palette destinations, settings, nested records, "
             "desktop journeys, tool references, named scenes, source grammars and launch flags. The tables below include workflows outside those registries.",
             "", "The source grammars use system ICU. Check unusual patterns and imported scheme styles against representative files. "
             "There is also a deployment difference. The [Blood application](../blood/native/macos.version) targets macOS 14.4 "
             "and the [Rust bundle](../Cargo.toml) declares macOS 12.", "",
             "Native rows describe what still needs a real desktop, service, printer or second Mac. "
             "Narrower checks remain for explicit bidirectional embeddings, very large images, live citation providers, "
             "browser activation and actual Finder and Trash operations.",
             "", "## Open items"]
    for state in ("Gap", "Partial", "Native"):
        labels = [title for key, title in features if state == key]
        if labels:
            guide += ["", f"**{state}**", ""] + [f"- {title}" for title in labels]
    for line in lines:
        if not line:
            continue
        if line.startswith("#"):
            guide += ["", "#" + line]
            table(guide, ["Feature and Rust source", "State", "Blood", "Checks", "Assessment"])
        else:
            state, title, rust_file, code, test, _, note = line.split("\t")
            sources = names(rust_file)
            links = [ref(f"src/{source}.rs", title if i == 0 else source.rsplit("/", 1)[-1])
                     for i, source in enumerate(sources)]
            row(guide, " · ".join(links), state, modules(code), checks(test), note)
    guide += ["", "## Maintaining this audit", "",
              "Edit [the feature map](../blood/tests/parity.tsv) and [the registry mappings](../blood/tests/parity.py). "
              "Run `python3 blood/tests/parity.py --write` to refresh both documents. "
              f"Run it without flags to check for changes. The map cites {len(suites)} checks and fixtures. "
              "Run `python3 -B blood/tests/journeys.py --list` for a desktop journey index. "
              "Use the [test guide](test-feedback-loop.md) and "
              "[Blood test commands](../blood/README.md#verify) for actual runtime coverage. "
              "Real external accounts, physical printing and the global desktop are not exercised by the inventory."]
    inventory = ["# Rust to Blood inventory", "", "[Feature assessment and open items](blood-parity.md)", "",
                 "This is a reproducible source audit. A source reference or test name is not a test result.",
                 "", "## Desktop journeys", "",
                 f"All {len(by_journey)} individual [Rust journey names](../scripts/test-desktop-ui.py), excluding "
                 "the two group names `all` and `tex`. The closest Blood checks cover the behavior described "
                 "in the feature assessment. No claim of identical event sequences is implied."]
    table(inventory, ["Rust journey", "Area", "State", "Closest Blood checks"])
    for key, (state, title, test) in sorted(by_journey.items()):
        row(inventory, f"`{key}`", title, state, checks(test))
    inventory_commands(inventory)
    inventory_settings(inventory)
    inventory_cli(inventory)
    inventory_grammars(inventory)
    return {"docs/blood-parity.md": guide, "docs/blood-parity-inventory.md": inventory}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    for filename, lines in render().items():
        text = "\n".join(lines) + "\n"
        if args.write:
            (ROOT / filename).write_text(text)
        elif read(filename) != text:
            raise SystemExit(f"Inventory changed. Review {filename} and run with --write.")
        tables = sum(s.startswith("|---") for s in lines)
        entries = sum(s.startswith("| ") for s in lines) - tables
        print("PASS", filename, entries, "entries across", tables, "tables")
