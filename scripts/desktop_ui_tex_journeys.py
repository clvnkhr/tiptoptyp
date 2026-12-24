"""Native TeX journeys; fixtures are real files and tools are never mocked."""
from desktop_ui_tex_editor_features import TexEditorFeaturesJourneys, tex_editor_disk_receipt
from desktop_ui_keys import Key

TEX_JOURNEYS = ("tex_editing", "tex_backslash_closers", "tex_intelligence", "tex_reference_hover", "tex_save", "tex_preview_scroll", "harper_math_prose", "harper_settings")
TEX_SOURCE = "\\documentclass{article}\n\\begin{document}\nA sample with $\\alpha + \\alpha$.\n\\end{document}\n"


TEX_PARITY_SOURCE = (
    "\\documentclass{article}\n"
    "\\usepackage{amsmath}\n"
    "\\newcommand{\\parityname}{Native}\n"
    "\\begin{document}\n"
    "\\section{Native parity section}\n"
    "\\label{sec:parity}\n"
    "\\input{parity-child}\n"
    "See \\ref{sec:parity} and \\ref{sec:child}.\n"
    "% table insertion\n\n"
    "\\nocite{parityreference}\n"
    "\\bibliographystyle{plain}\n"
    "\\bibliography{parity-references}\n"
    "\\end{document}\n"
)
TEX_PARITY_CHILD = (
    "\\subsection{Included parity section}\n"
    "\\label{sec:child}\n"
    "Included body.\n"
)
TEX_PARITY_BIBLIOGRAPHY = (
    "@article{parityreference,\n"
    "  author = {Native, Test},\n"
    "  title = {Bibliography dependency},\n"
    "  journal = {Editor Test Journal},\n"
    "  year = {2026}\n"
    "}\n"
)


def tex_source_owner_preserved(document, previous):
    """Tab activation rekeys revisions; compare the visible source and owner instead."""
    import re
    fields = ("path", "active_tab_id", "document_kind", "source_fingerprint",
              "source_bytes", "cursor", "dirty")
    for state in (previous, document):
        if (not isinstance(state, dict) or not all(field in state for field in fields)
                or state["path"] is not None and not isinstance(state["path"], str)
                or type(state["active_tab_id"]) is not int or state["active_tab_id"] < 0
                or not isinstance(state["document_kind"], str)
                or not isinstance(state["source_fingerprint"], str)
                or not re.fullmatch(r"[0-9a-f]{16}", state["source_fingerprint"])
                or type(state["source_bytes"]) is not int or state["source_bytes"] < 0
                or type(state["dirty"]) is not bool
                or not isinstance(state["cursor"], list) or len(state["cursor"]) != 2
                or any(type(position) is not int or position < 0 for position in state["cursor"])):
            raise AssertionError("Complete source ownership observation is required")
    return all(document[field] == previous[field] for field in fields)


def tex_parity_index_ready(document, main, child):
    """Require the actual completed TeX graph, including its source identities."""
    from desktop_ui_journeys import fingerprint
    import re
    index = document.get("project_index")
    if not isinstance(index, dict) or type(index.get("pending")) is not bool:
        raise AssertionError("TeX project-index observation is missing")
    digest = lambda value: isinstance(value, str) and re.fullmatch(r"[0-9a-f]{16}", value)
    for field in ("outline", "symbols", "labels", "references"):
        entries = index.get(field)
        if not isinstance(entries, list) or any(
                not isinstance(row, dict) or not digest(row.get("name"))
                or not digest(row.get("path")) or type(row.get("line")) is not int
                or row["line"] < 1 for row in entries):
            raise AssertionError("Incomplete TeX project-index rows: " + field)
    for field in ("packages", "subfiles"):
        entries = index.get(field)
        if not isinstance(entries, list) or not all(digest(value) for value in entries):
            raise AssertionError("Incomplete TeX project-index entries: " + field)
    if "warning" not in index or index["warning"] is not None and not digest(index["warning"]):
        raise AssertionError("Incomplete TeX project-index warning state")
    if index["pending"] or index["warning"] is not None:
        return False
    bibliography = child.with_name("parity-references.bib")
    main, child = fingerprint(str(main.resolve())), fingerprint(str(child.resolve()))
    expected = {
        "outline": [("Native parity section", main, 5, 1),
                    ("Included parity section", child, 1, 2)],
        "symbols": [("\\parityname", main, 3)],
        "labels": [("sec:parity", main, 6), ("sec:child", child, 2)],
        "references": [("sec:parity", main, 8), ("sec:child", main, 8)],
    }
    for field, rows in expected.items():
        if len(index[field]) != len(rows):
            return False
        for name, path, line, *level in rows:
            if not any(row["name"] == fingerprint(name) and row["path"] == path
                       and row["line"] == line
                       and (not level or type(row.get("level")) is int and row["level"] == level[0])
                       for row in index[field]):
                return False
    return (index["packages"] == [fingerprint("amsmath")]
            and index["subfiles"] == [child, fingerprint(str(bibliography.resolve()))])


HARPER_TYPOS = "This sentence contains a misspelld word.\nThis is the the simple result.\n"
HARPER_FORMATTED_REPETITION = "This is the #emph[the] result.\n"


def native_button_ready(receipt, title, require_enabled=True):
    """Require one complete native button observation; never guess from sleeps."""
    return (isinstance(receipt, dict) and receipt.get('requested_title') == title
            and type(receipt.get('count')) is int and receipt['count'] == 1
            and receipt.get('complete') is True and receipt.get('role') == 'AXButton'
            and receipt.get('title') == title and type(receipt.get('enabled')) is bool
            and (receipt['enabled'] or not require_enabled))


def native_path_entry_ready(receipt):
    """macOS 14 exposes Go to Folder as GoToWindow, without a Go button."""
    if not isinstance(receipt, dict) or receipt.get('complete') is not True:
        return False
    window = receipt.get('focused_window')
    if (not isinstance(window, dict) or window.get('role') != 'AXSheet'
            or window.get('identifier') != 'GoToWindow'):
        return False
    ancestry = receipt.get('focused_ancestry')
    if not isinstance(ancestry, list):
        return False
    # Some native Go-to-Folder sheets expose no focused UI element at all.
    # Their exact focused-window identity proves the phase. When focus ancestry
    # is exposed, insist it belongs to that sheet and starts at an input field.
    return not ancestry or (
        isinstance(ancestry[0], dict)
        and ancestry[0].get('role') in ('AXTextField', 'AXComboBox', 'AXTextArea')
        and any(isinstance(parent, dict) and parent.get('identifier') == 'GoToWindow'
                and parent.get('role') == 'AXSheet' for parent in ancestry))


def harper_fresh(document, source, path, locations):
    """Require the completed writing result, not merely an idle old result."""
    from desktop_ui_journeys import fingerprint
    return document["path"] == str(path) \
        and document["source_fingerprint"] == fingerprint(source) \
        and document["source_bytes"] == len(source.encode("utf-8")) \
        and document["writing_current"] and not document["writing_pending"] \
        and document["writing_count"] == len(locations) \
        and document["writing_locations"] == locations \
        and document["writing_lines"] == [location[0] for location in locations] \
        and document["writing_paths"] == [str(path)] * len(locations)


def harper_problem_index(document, source, path, locations, location):
    """Resolve a live Harper row by source position, independent of provider order."""
    if not harper_fresh(document, source, path, locations):
        return None
    rows, count = document.get("diagnostic_rows"), document.get("raw_diagnostic_count")
    if type(count) is not int or count < 0 or not isinstance(rows, list) or len(rows) != count:
        raise AssertionError("Harper problem source identities are unavailable")
    for index, row in enumerate(rows):
        if (not isinstance(row, dict) or type(row.get("index")) is not int or row["index"] != index
                or "provider" not in row or row["provider"] is not None and not isinstance(row["provider"], str)
                or type(row.get("suppressed")) is not bool
                or any(key not in row or row[key] is not None
                       and (type(row[key]) is not int or row[key] <= 0) for key in ("line", "column"))):
            raise AssertionError("Harper problem source identities are incomplete")
    matches = [row["index"] for row in rows if row["provider"] == "Harper"
               and not row["suppressed"] and [row["line"], row["column"]] == location]
    if len(matches) > 1:
        raise AssertionError("Harper problem position is ambiguous")
    return matches[0] if matches else None


def diagnostic_suppression_fixture(suffix):
    """Keep line positions fixed while switching one real exclusion on and off."""
    if suffix not in ("typ", "tex"):
        raise ValueError("Suppression fixture requires a Typst or TeX document")
    marker = "//" if suffix == "typ" else "%"
    header = "" if suffix == "typ" else "\\documentclass{article}\n\\begin{document}\n"
    footer = "" if suffix == "typ" else "\\end{document}\n"
    source = header + (marker + " ttt: on\n").join([HARPER_TYPOS] * 3) + footer
    active = source.replace("ttt: on", "ttt: off", 1)
    offset = header.count("\n")
    locations = [[line + offset, column] for line, column in
                 ((1, 26), (2, 9), (4, 26), (5, 9), (7, 26), (8, 9))]
    return source, active, locations


def diagnostic_control_marker_lines(document, source, path, markers=None):
    """Identify only standalone fixture comments matching effective marker identities."""
    from desktop_ui_comment_controls_journeys import (
        DEFAULT_COMMENT_MARKERS, comment_marker_body, comment_markers_applied,
    )
    markers = DEFAULT_COMMENT_MARKERS if markers is None else markers
    if not comment_markers_applied(document, markers):
        raise AssertionError('Expected comment-control marker settings are not effective')
    identities = {comment_marker_body(value) for pair in markers.values() for value in pair}
    suffix = path.suffix.lower()
    if suffix not in ('.typ', '.tex'):
        raise AssertionError('Comment-control diagnostic evidence requires a Typst or TeX file')
    prefix = '//' if suffix == '.typ' else '%'
    return {index for index, line in enumerate(source.split('\n'), 1)
            if line.lstrip().startswith(prefix)
            and comment_marker_body(line.lstrip()[len(prefix):]) in identities}


def harper_suppression_result(document, source, path, locations, visible_locations, *, markers=None):
    """Prove actual raw findings survive while exact Problems rows are excluded."""
    from desktop_ui_problems_journeys import problems_state
    from desktop_ui_comment_controls_journeys import DEFAULT_COMMENT_MARKERS, comment_markers_applied
    markers = DEFAULT_COMMENT_MARKERS if markers is None else markers
    if not comment_markers_applied(document, markers):
        return False
    ltex = document.get('ltex')
    if (not isinstance(ltex, dict)
            or any(type(ltex.get(field)) is not bool for field in ('enabled', 'current'))):
        raise AssertionError('LTeX diagnostic readiness inspection is unavailable')
    # Both providers publish into Problems. A current Harper result must not
    # authorize stability while an enabled LTeX request can still add rows.
    if ltex['enabled'] and not ltex['current']:
        return False
    metadata = diagnostic_control_marker_lines(document, source, path, markers)
    raw_locations = document.get('writing_locations')
    lines = source.split('\n')
    if (not isinstance(raw_locations, list) or any(
            not isinstance(location, list) or len(location) != 2
            or any(type(value) is not int or value < 1 for value in location)
            for location in raw_locations)):
        raise AssertionError('Harper raw source locations are incomplete')
    if (any(location[0] > len(lines) or location[1] > len(lines[location[0] - 1]) + 1
            for location in raw_locations)
            or [location for location in raw_locations if location[0] not in metadata] != locations
            or not harper_fresh(document, source, path, raw_locations)
            or document.get("panel") != "Problems"):
        return False
    count, rows = document.get("raw_diagnostic_count"), document.get("diagnostic_rows")
    if type(count) is not int or count < 0 or not isinstance(rows, list) or len(rows) != count:
        raise AssertionError("Suppression diagnostic row inspection is unavailable")
    for index, row in enumerate(rows):
        if (not isinstance(row, dict) or type(row.get("index")) is not int or row["index"] != index
                or "provider" not in row or row["provider"] is not None and not isinstance(row["provider"], str)
                or type(row.get("suppressed")) is not bool
                or any(key not in row or row[key] is not None
                       and (type(row[key]) is not int or row[key] <= 0) for key in ("line", "column"))):
            raise AssertionError("Suppression diagnostic source identity is incomplete")
    layout = problems_state(document)
    if (layout["query"] or any(layout[key] is not None for key in ("source", "type", "category"))
            or layout["grouped"]):
        return False
    harper_rows = [row for row in rows if row["provider"] == "Harper"]
    if ([[row["line"], row["column"]] for row in harper_rows] != raw_locations
            or any(row['line'] in metadata and not row['suppressed'] for row in rows)):
        return False
    unsuppressed = [row["index"] for row in rows if not row["suppressed"]]
    visible = layout["visible_indices"]
    actual = [[rows[index]["line"], rows[index]["column"]] for index in visible
              if rows[index]["provider"] == "Harper"]
    return (actual == visible_locations and visible == unsuppressed
            and type(document.get("diagnostic_count")) is int
            and document["diagnostic_count"] == len(unsuppressed) == layout["total_count"]
            and layout["visible_count"] == layout["displayed_count"] == len(unsuppressed)
            and all(row["suppressed"] is (row['line'] in metadata
                                          or [row["line"], row["column"]] not in visible_locations)
                    for row in harper_rows))


def harper_settings_applied(document, dictionary, ignore_names):
    """Observe applied preferences without exposing personal dictionary contents."""
    from desktop_ui_journeys import fingerprint
    return document.get("harper_dictionary_fingerprint") == fingerprint(dictionary) \
        and document.get("harper_ignore_capitalized_names") is ignore_names



def harper_rule_result(document, source, path, locations, enabled):
    """An applied rule must produce fresh results while preserving real findings."""
    from desktop_ui_journeys import fingerprint
    rules = document.get("writing_rules")
    overrides = document.get("harper_rule_overrides")
    actual = document.get("writing_locations")
    return (document.get("path") == str(path)
            and document.get("source_fingerprint") == fingerprint(source)
            and document.get("writing_current") is True
            and document.get("writing_pending") is False
            and isinstance(overrides, dict)
            and overrides.get("NoFrenchSpaces") is enabled
            and isinstance(rules, list) and rules.count("NoFrenchSpaces") == int(enabled)
            and document.get("writing_count") == len(locations) + int(enabled)
            and isinstance(actual, list)
            and actual == sorted(locations + ([[5, 26]] if enabled else []))
            and document.get("writing_paths") == [str(path)] * len(actual))



def quiet_badness_result(document):
    """The visible result must keep correctness findings and omit brace-style advice."""
    current = document.get("tex_diagnostics_current")
    codes = document.get("badness_visible_codes")
    return (isinstance(current, list) and len(current) >= 2 and current[1] is True
            and isinstance(codes, list) and bool(codes)
            and all(isinstance(code, str) and code.strip('"') != "redundant-script-braces"
                    for code in codes))


def display_paragraph_result(document, invalid):
    """Require the complete current Badness result for this fixture state."""
    current = document.get('tex_diagnostics_current')
    counts = document.get('tex_diagnostic_counts')
    codes = document.get('badness_visible_codes')
    expected = ['math-paragraph-break'] if invalid else []
    return (isinstance(current, list) and len(current) >= 2 and current[1] is True
            and isinstance(counts, list) and len(counts) >= 2
            and type(counts[1]) is int and counts[1] == len(expected)
            and isinstance(codes, list) and all(isinstance(code, str) for code in codes)
            and [code.strip('"') for code in codes] == expected)


def assert_harper_stale(document, previous):
    """An edit must retain its last published result until the new one arrives."""
    if document["writing_current"] or not document["writing_pending"]:
        raise AssertionError("did not observe Harper's stale result during the edit debounce")
    for field in ("writing_count", "writing_fingerprint", "writing_lines",
                  "writing_locations", "writing_paths"):
        if document[field] != previous[field]:
            raise AssertionError("Harper discarded or changed stale diagnostics before refreshing")


def settings_json_query_selected(state):
    """A fresh focused field acknowledges Select All before native typing starts."""
    query = state.get("document", {}).get("settings_json", {}).get("query")
    target = state.get("targets", {}).get("settings.json.find")
    if not isinstance(query, str) or not isinstance(target, dict):
        return False
    selection = target.get("selection")
    age = target.get("age_ms")
    return (target.get("enabled") is True and target.get("focused") is True
            and type(age) in (int, float) and 0 <= age <= 500
            and isinstance(selection, list) and len(selection) == 2
            and all(type(position) is int for position in selection)
            and sorted(selection) == [0, len(query)])


class TexJourneys(TexEditorFeaturesJourneys):
    def wait_settings_json_query_selection(self):
        import time
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline:
            if settings_json_query_selected(self.snapshot()):
                return
            time.sleep(0.05)
        raise AssertionError("settings JSON query did not acknowledge Select All")

    def tex_document(self):
        from pathlib import Path
        path = self.directory / "journey.tex"
        if self.snapshot()["document"]["path"] != str(path):
            path.write_text(TEX_SOURCE)
            self.open_native_file(path)
        else:
            self.click("editor.source")
        return Path(path)

    def tex_settings(self, replacements, *, leave_open=False):
        """Edit the complete settings schema through its real JSON editor."""
        self.settings()
        if not self.snapshot()["document"]["settings_json"]["visible"]:
            self.click("settings.json.mode", require_hover=True)
        self.wait("JSON settings ready", lambda d: d["settings_json"]["visible"])
        for old, new in replacements:
            self.key(Key.F)
            self.wait_target("settings.json.find", focused=True)
            state = self.snapshot()
            query = state["document"]["settings_json"]["query"]
            # Native menu commands are asynchronous. Do not send text until
            # the existing query's selection confirms Cmd+A was consumed.
            # Empty/already-selected queries need no additional command.
            if query and not settings_json_query_selected(state):
                self.key(Key.A)
                self.wait_settings_json_query_selection()
            self.native("text", old)
            self.wait("settings query entered", lambda d: d["settings_json"]["query"] == old)
            self.key(Key.RETURN, "none")
            self.wait_target("settings.json", focused=True)
            before = self.snapshot()["document"]["settings_json"]["fingerprint"]
            self.paste_source(new, lambda: self.wait("TeX settings edit validates", lambda d: d["settings_json"]["fingerprint"] != before and d["settings_json"]["valid"]))
        self.click("settings.json.save", require_hover=True)
        self.wait("TeX settings saved", lambda d: d["settings_json"]["saved"])
        if not leave_open:
            self.close_settings()
            self.click("editor.source")

    def wait_native_button(self, title, require_enabled=True):
        import time
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline:
            receipt = self.native("ax-button-title", title)
            if native_button_ready(receipt, title, require_enabled):
                return
            time.sleep(.05)
        raise AssertionError("Native dialog button did not become ready: " + title)

    def wait_native_path_entry(self):
        import time
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline:
            if native_path_entry_ready(self.native("ax-dialog-state")):
                return
            time.sleep(.05)
        raise AssertionError("Native Go-to-Folder path entry did not become ready")

    def open_native_file(self, path, *, focus_source=True):
        """Open an exact path using native readiness instead of fixed sleeps."""
        self.focus_document_window()
        self.key(Key.O)
        # No selected file is required yet; the Open button may be disabled.
        self.wait_native_button("Open", require_enabled=False)
        self.key(Key.G, "cmd+shift")
        self.wait_native_path_entry()
        self.key(Key.A)
        self.native("text", str(path))
        self.key(Key.RETURN, "none")
        self.wait_native_button("Open")
        self.native("ax-press-title", "Open")
        opened = self.wait("native file opened", lambda d: d["path"] == str(path), timeout=15)
        if focus_source:
            self.click("editor.source")
            return self.wait("opened source owns keyboard", lambda d:
                             d["path"] == str(path) and d["editor_keyboard_focused"])
        return opened

    def harper_suppression(self, suffix, path, original):
        """Switch exclusions in real editable source without deleting provider results."""
        source, active, locations = diagnostic_suppression_fixture(suffix)
        panel = self.snapshot()["document"]["panel"]
        if panel is None:
            self.key(Key.DIGIT_5)
        self.click("panel.problems")
        self.key(Key.F)
        self.wait_target("problems.search", focused=True)
        layout = self.snapshot()["document"]["problems"]
        if layout["query"] or any(layout[key] is not None for key in ("source", "type", "category")):
            self.click("problems.reset")
        if layout["grouped"]:
            self.click("problems.grouping")
        for phase, text, visible in (("all", source, locations),
                                     ("excluded", active, locations[:2] + locations[4:]),
                                     ("restored", source, locations)):
            self.click("editor.source")
            self.key(Key.A)
            self.paste_source(text)
            predicate = lambda d: harper_suppression_result(d, text, path, locations, visible)
            state = self.wait("Real " + suffix + " diagnostics " + phase + " around ttt markers",
                              predicate, timeout=30)["document"]
            self.stable_state(predicate)
            self.record("harper.suppression", language=suffix, phase=phase,
                        source_fingerprint=state["source_fingerprint"],
                        raw_locations=state["writing_locations"], visible_locations=visible,
                        raw_diagnostic_count=state["raw_diagnostic_count"],
                        diagnostic_count=state["diagnostic_count"])
            if path.read_text() != original:
                raise AssertionError("Diagnostic exclusions changed the saved source document")
        self.click("editor.source")
        self.key(Key.A)
        self.paste_source(original)
        self.wait("Original " + suffix + " grammar fixture restores after exclusion checks",
                  lambda d: harper_fresh(d, original, path, []), timeout=30)
        if panel is None:
            self.key(Key.DIGIT_5)
            self.wait("Exclusion checks restore the closed bottom panel", lambda d: d["panel"] is None)
        elif panel != "Problems":
            self.click("panel." + panel.lower())
            self.wait("Exclusion checks restore the original bottom tab", lambda d: d["panel"] == panel)
        self.click("editor.source")

    def harper_math_prose(self):
        from pathlib import Path
        count = self.snapshot()["document"]["tabs"]
        self.tex_settings([('"english_grammar": false', '"english_grammar": true'),
                           ('"auto_save": true', '"auto_save": false'),
                           ('"build_enabled": true', '"build_enabled": false')])
        for suffix in ("typ", "tex"):
            source = (Path(__file__).resolve().parent.parent / "manual-tests" /
                      ("harper-math-prose." + suffix)).read_text()
            path = self.directory / ("harper-math-prose." + suffix)
            path.write_text(source)
            self.open_native_file(path)
            self.wait("correct " + suffix + " sentences survive display math and compounds",
                      lambda d: harper_fresh(d, source, path, []), timeout=30)
            self.stable_state(lambda d: harper_fresh(d, source, path, []))
            self.key(Key.DOWN, "cmd")
            typos = HARPER_TYPOS + (HARPER_FORMATTED_REPETITION if suffix == "typ" else "")
            if suffix == "tex":
                # The final newline leaves the caret below \end{document}.
                # Move to that line's beginning before typing ordinary prose.
                self.key(Key.UP, "none")
                self.key(Key.LEFT, "cmd")
                prefix = source.removesuffix("\\end{document}\n")
                # Smart Return keeps an extra blank line before the closing environment.
                expected = prefix + typos + "\n\\end{document}\n"
            else:
                prefix = source
                expected = source + typos
            self.wait("Harper typo insertion caret is exact",
                      lambda d: d["cursor"] == [len(prefix), len(prefix)])
            for line in typos.splitlines():
                self.native("text", line)
                self.key(Key.RETURN, "none")
            self.source_is(expected)
            first_line = prefix.count("\n") + 1
            locations = [[first_line, 26], [first_line + 1, 9]]
            if suffix == "typ":
                locations.append([first_line + 2, 9])
            errors = self.wait("Harper reports only the intentional " + suffix + " typo and repetition",
                               lambda d: harper_fresh(d, expected, path, locations), timeout=30)["document"]
            self.stable_state(lambda d: harper_fresh(d, expected, path, locations))
            self.record("harper.math-prose", language=suffix, source_fingerprint=errors["source_fingerprint"],
                        writing_fingerprint=errors["writing_fingerprint"], locations=locations,
                        original_paths=errors["writing_paths"])
            self.key(Key.A)

            def corrected_with_stale_diagnostics():
                stale = self.source_is(source)["document"]
                assert_harper_stale(stale, errors)
                self.record("harper.stale-preserved", language=suffix,
                            source_fingerprint=stale["source_fingerprint"],
                            writing_fingerprint=stale["writing_fingerprint"])

            self.paste_source(source, corrected_with_stale_diagnostics)
            self.wait("fresh corrected " + suffix + " prose replaces stale diagnostics",
                      lambda d: harper_fresh(d, source, path, []), timeout=30)
            self.stable_state(lambda d: harper_fresh(d, source, path, []))
            if path.read_text() != source:
                raise AssertionError("Harper journey wrote edits to disk despite disabled autosave")
            self.harper_suppression(suffix, path, source)
            self.close_scratch(count)
        self.tex_settings([('"english_grammar": true', '"english_grammar": false'),
                           ('"auto_save": false', '"auto_save": true'),
                           ('"build_enabled": false', '"build_enabled": true')])

    def click_harper_problem_action(self, source, path, locations, location, action):
        """Find the actual row afresh before clicking its visible native action."""
        if action not in ("dictionary", "fix"):
            raise ValueError("Unknown Harper problem action")
        ready = self.wait("Current Harper problem action has an exact source owner", lambda d:
                          harper_problem_index(d, source, path, locations, location) is not None,
                          timeout=30)["document"]
        index = harper_problem_index(ready, source, path, locations, location)
        target = f"problem.{index}.{action}"
        self.wait_target(target)
        current = self.snapshot()["document"]
        if harper_problem_index(current, source, path, locations, location) != index:
            raise AssertionError("Harper row changed ownership before its action")
        self.click(target)
        return current

    def harper_problem_fixes(self, path):
        """Use real Harper suggestions; each source transaction must undo once."""
        from desktop_ui_journeys import fingerprint
        source = "This is the the result.\nThis is an useful result.\n"
        locations = [[1, 9], [2, 9]]
        self.click("editor.source")
        self.key(Key.A)
        self.paste_source(source)
        self.wait("Both real Harper grammar corrections are current", lambda d:
                  harper_fresh(d, source, path, locations), timeout=30)
        self.scroll_problems(100)
        self.wait_target("problems.fix_all")
        for location in locations:
            ready = self.snapshot()["document"]
            index = harper_problem_index(ready, source, path, locations, location)
            if index is None:
                raise AssertionError("Real Harper correction has no Problems row")
            self.wait_target(f"problem.{index}.fix")
        if self.capture_review:
            self.record("harper.review", mode="automatic-fixes")
            self.capture_viewport("main")
        self.click_harper_problem_action(source, path, locations, locations[0], "fix")
        single = "This is the result.\nThis is an useful result.\n"
        self.wait("One row fix changes only the selected real grammar problem", lambda d:
                  harper_fresh(d, single, path, [locations[1]]), timeout=30)
        self.click("editor.source")
        self.key(Key.Z)
        self.wait("One Undo restores the individual correction", lambda d:
                  harper_fresh(d, source, path, locations), timeout=30)
        self.wait_target("problems.fix_all")
        self.click("problems.fix_all")
        fixed = "This is the result.\nThis is a useful result.\n"
        self.wait("Fix all applies both current unambiguous corrections", lambda d:
                  harper_fresh(d, fixed, path, []), timeout=30)
        self.stable_state(lambda d: harper_fresh(d, fixed, path, []))
        self.click("editor.source")
        self.key(Key.Z)
        self.wait("One Undo restores both bulk corrections together", lambda d:
                  harper_fresh(d, source, path, locations), timeout=30)
        self.record("harper.problem_fixes", individual_undo=True, bulk_undo=True,
                    before_fingerprint=self.snapshot()["document"]["source_fingerprint"],
                    fixed_fingerprint=fingerprint(fixed))

    def harper_settings(self):
        """Form edits must refresh real Harper results without editing the source."""
        from desktop_ui_journeys import fingerprint
        count = self.snapshot()["document"]["tabs"]
        self.tex_settings([('"english_grammar": false', '"english_grammar": true'),
                           ('"auto_save": true', '"auto_save": false'),
                           ('"build_enabled": true', '"build_enabled": false')])
        source = ("We inspect qzorthal today.\n"
                  "We inspect QzorNim today.\n"
                  "This sentence contains a misspelld word.\n"
                  "This is the the simple result.\n"
                  "This is a short sentence.  This is another short sentence.\n"
                  "Misspelld follows.\n")
        path = self.directory / "harper-settings.typ"
        path.write_text(source)
        self.open_native_file(path)
        locations = [[1, 12], [2, 12], [3, 26], [4, 9], [6, 1]]
        self.wait("Harper reports unknown words, sentence-initial typo and repetition",
                  lambda d: harper_fresh(d, source, path, locations), timeout=30)
        panel = self.snapshot()["document"]["panel"]
        if panel is None:
            self.key(Key.DIGIT_5)
        self.click("panel.problems")
        self.key(Key.F)
        self.wait_target("problems.search", focused=True)
        layout = self.snapshot()["document"]["problems"]
        if layout["query"] or any(layout[key] is not None for key in ("source", "type", "category")):
            self.click("problems.reset")
        if layout["grouped"]:
            self.click("problems.grouping")
        self.click("problems.source")
        self.click("problems.source.Harper")
        self.scroll_problems(100)
        row = harper_problem_index(self.snapshot()["document"], source, path, locations, locations[0])
        if row is None:
            raise AssertionError("The actual qzorthal spelling problem is missing")
        self.wait_target(f"problem.{row}.dictionary")
        if self.capture_review:
            self.record("harper.review", mode="dictionary-action")
            self.capture_viewport("main")
        before_add = self.click_harper_problem_action(source, path, locations, locations[0], "dictionary")
        self.wait("Problems Add word applies the editable dictionary without source edits", lambda d:
                  harper_settings_applied(d, "qzorthal", False)
                  and tex_source_owner_preserved(d, before_add)
                  and harper_fresh(d, source, path, locations[1:]), timeout=30)
        self.stable_state(lambda d: harper_fresh(d, source, path, locations[1:]))

        def dictionary_edit(value, ignore_names, expected):
            self.settings()
            self.setting_section("Personal dictionary", "Personal dictionary")
            self.click("settings.harper.dictionary")
            self.wait_target("settings.harper.dictionary", focused=True)
            self.key(Key.A)
            if value:
                self.native("text", value)
            else:
                self.key(Key.DELETE, "none")
            self.wait("personal dictionary form applies without editing source", lambda d:
                      harper_settings_applied(d, value, ignore_names)
                      and d["source_fingerprint"] == fingerprint(source))
            if self.capture_review and value:
                self.capture_viewport("settings")
            self.close_settings()
            self.wait("dictionary edit refreshes Harper at original source locations", lambda d:
                      harper_fresh(d, source, path, expected), timeout=30)
            self.stable_state(lambda d: harper_fresh(d, source, path, expected))

        def toggle_names(value, dictionary, expected):
            self.settings()
            self.setting_section("capitalized names", "Harper: ignore capitalized names")
            self.click("settings.harper.ignore_names")
            self.wait("capitalized name preference applies", lambda d:
                      harper_settings_applied(d, dictionary, value)
                      and d["source_fingerprint"] == fingerprint(source))
            self.close_settings()
            self.wait("name filtering preserves lowercase typos and repetition", lambda d:
                      harper_fresh(d, source, path, expected), timeout=30)
            self.stable_state(lambda d: harper_fresh(d, source, path, expected))

        toggle_names(True, "qzorthal", locations[2:])
        without_name = [locations[0], *locations[2:]]
        dictionary_edit("", True, without_name)
        dictionary_edit("qzorthal", True, locations[2:])
        dictionary_edit("", True, without_name)
        toggle_names(False, "", locations)
        self.tex_settings([('"NoFrenchSpaces": false', '"NoFrenchSpaces": true')])
        self.wait("enabling a style rule refreshes results without dropping real errors", lambda d:
                  harper_rule_result(d, source, path, locations, True), timeout=30)
        self.tex_settings([('"NoFrenchSpaces": true', '"NoFrenchSpaces": false')])
        self.wait("restoring quiet defaults removes only the style finding", lambda d:
                  harper_rule_result(d, source, path, locations, False), timeout=30)
        self.stable_state(lambda d: harper_rule_result(d, source, path, locations, False))
        if path.read_text() != source:
            raise AssertionError("Harper settings altered the fixture on disk")
        self.record("harper.settings", source_fingerprint=fingerprint(source),
                    dictionary_added_from_problem=True, dictionary_restored=True, names_restored=True,
                    sentence_initial_typo_preserved=True,
                    original_paths=self.snapshot()["document"]["writing_paths"])
        self.harper_problem_fixes(path)
        if path.read_text() != source:
            raise AssertionError("Problems fixes wrote the fixture despite disabled autosave")
        self.scroll_problems(100)
        self.click("problems.reset")
        if panel is None:
            self.click("panel.close")
            self.wait("Harper actions restore the closed bottom panel", lambda d: d["panel"] is None)
        elif panel != "Problems":
            self.click("panel." + panel.lower())
            self.wait("Harper actions restore the original bottom tab", lambda d: d["panel"] == panel)
        self.close_scratch(count)
        self.tex_settings([('"english_grammar": true', '"english_grammar": false'),
                           ('"auto_save": false', '"auto_save": true'),
                           ('"build_enabled": false', '"build_enabled": true')])

    def tex_editing(self):
        from desktop_ui_journeys import fingerprint
        path = self.tex_document()
        self.tex_settings([('"auto_save": true', '"auto_save": false')])
        self.key(Key.A)
        self.paste_source(TEX_SOURCE)
        self.tex_editor_features()
        self.key(Key.DOWN, "cmd")
        suffix = "% café 🙂"
        self.native("text", suffix)
        typed = TEX_SOURCE + suffix
        self.wait("TeX typing preserves Unicode caret", lambda d: d["source_fingerprint"] == fingerprint(typed) and d["cursor"] == [len(typed), len(typed)] and d["dirty"])
        self.key(Key.Z)
        self.source_is(TEX_SOURCE)
        self.key(Key.Z, "cmd+shift")
        self.wait("TeX redo restores post-edit caret", lambda d: d["source_fingerprint"] == fingerprint(typed) and d["cursor"] == [len(typed), len(typed)])
        self.native("text", "!")
        self.source_is(typed + "!")
        long_text = TEX_SOURCE.replace("\\end{document}", "".join(f"% α long source line {index:03}\n" for index in range(320)) + "\\end{document}")
        self.key(Key.A)
        self.paste_source(long_text)
        self.key(Key.DOWN, "cmd")
        self.native("text", "% long edit")
        self.wait("long TeX edit keeps the caret at the input", lambda d: d["source_fingerprint"] == fingerprint(long_text + "% long edit") and d["cursor"] == [len(long_text) + 11, len(long_text) + 11])
        self.key(Key.Z)
        self.source_is(long_text)
        self.key(Key.Z, "cmd+shift")
        self.source_is(long_text + "% long edit")
        self.key(Key.A)
        self.paste_source("  α sample\n\tbeta\nlast")
        self.key(Key.A)
        self.key(Key.SLASH)
        self.source_is("  % α sample\n\t% beta\n% last")
        self.key(Key.SLASH)
        self.source_is("  α sample\n\tbeta\nlast")
        self.key(Key.UP, "cmd")
        self.key(Key.DOWN, "shift")
        self.key(Key.SLASH)
        self.source_is("  % α sample\n\t% beta\nlast")
        self.key(Key.SLASH)
        self.source_is("  α sample\n\tbeta\nlast")
        self.key(Key.A)
        self.paste_source("α sample")
        for opener, closer in (("$", "$"), ("{", "}"), ("(", ")"), ("[", "]")):
            self.key(Key.A)
            self.native("text", opener)
            wrapped = opener + "α sample" + closer
            self.source_is(wrapped)
            self.key(Key.Z)
            self.source_is("α sample")
            self.key(Key.Z, "cmd+shift")
            self.source_is(wrapped)
            self.key(Key.Z)
            self.source_is("α sample")
        self.key(Key.A)
        self.paste_source(TEX_SOURCE)
        self.key(Key.F)
        self.wait("TeX Find focused", lambda d: d["find_focused"])
        self.click("find.query")
        self.key(Key.A)
        self.native("text", "\\alpha")
        self.wait("TeX command found", lambda d: d["find_selected"] is not None and d["find_query_fingerprint"] == fingerprint("\\alpha"))
        self.click("find.replace")
        self.wait("TeX Replace open", lambda d: d["replace_visible"])
        self.click("find.replacement")
        self.key(Key.A)
        self.native("text", "\\beta")
        self.click("find.replace_all")
        self.source_is(TEX_SOURCE.replace("\\alpha", "\\beta"))
        self.key(Key.ESCAPE, "none")
        self.wait("TeX Find closes", lambda d: not d["find_visible"])
        self.key(Key.Z)
        self.source_is(TEX_SOURCE)
        self.key(Key.Z, "cmd+shift")
        self.source_is(TEX_SOURCE.replace("\\alpha", "\\beta"))
        self.key(Key.Z)
        self.source_is(TEX_SOURCE)
        self.stable_state(lambda d: d["path"] == str(path) and d["source_fingerprint"] == fingerprint(TEX_SOURCE))
        if path.read_text() != TEX_SOURCE:
            raise AssertionError("TeX editing changed disk despite disabled autosave")
        self.tex_parity(path)
        self.tex_settings([('"auto_save": false', '"auto_save": true')])

    def tex_parity_command(self, query, action):
        self.palette_open()
        result = self.palette_query(query)
        if result["palette_selected"] != action or action not in result["palette_enabled"]:
            raise AssertionError("TeX palette command is missing or disabled: " + action)
        self.key(Key.RETURN, "none")
        self.wait("TeX palette command closes the palette", lambda d: not d["palette_visible"])

    def tex_parity(self, path):
        """Exercise language parity through real menus, grid edits and native Save."""
        from desktop_ui_journeys import fingerprint
        self.focus_document_window()
        original = self.snapshot()["document"]
        view = original["view_mode"]
        explorer = original["explorer_visible"]
        child = self.directory / "parity-child.tex"
        main = self.directory / "parity-main.tex"
        bibliography = self.directory / "parity-references.bib"
        child.write_text(TEX_PARITY_CHILD)
        main.write_text(TEX_PARITY_SOURCE)
        bibliography.write_text(TEX_PARITY_BIBLIOGRAPHY)
        self.click("editor.source")
        self.key(Key.A)
        self.paste_source(TEX_PARITY_SOURCE)
        self.key(Key.P, "cmd+alt")
        self.key(Key.DIGIT_3)
        self.wait("active native TeX source owns preview before indexing", lambda d:
                  d["path"] == str(path) and d["document_kind"] == "Tex"
                  and d["preview_tab_id"] == d["active_tab_id"]
                  and d["source_fingerprint"] == fingerprint(TEX_PARITY_SOURCE))
        self.wait("TeX index includes real included-file headings and cross references",
                  lambda d: tex_parity_index_ready(d, path, child), timeout=20)
        if not explorer:
            self.key(Key.DIGIT_1)
            self.wait("Explorer is visible for native preview selection", lambda d: d["explorer_visible"])
        before = self.snapshot()["document"]
        self.explorer_menu(main.name, "preview")
        owner = lambda d: tex_source_owner_preserved(d, before)
        self.wait("Explorer selects another TeX preview without switching the edited tab", lambda d:
                  owner(d) and d["preview_path"] == str(main)
                  and d["preview_tab_id"] != d["active_tab_id"]
                  and d["preview_backend"] == "PDFium" and d["preview_pdfium_ready"]
                  and not d["compile_indicator_spinning"], timeout=60)
        self.wait("TeX index follows the new preview owner rather than stale editor paths", lambda d:
                  owner(d) and tex_parity_index_ready(d, main, child), timeout=20)
        if self.capture_review:
            self.capture_viewport("main")
        self.record("tex.explorer_preview", source=path.name, preview=main.name,
                    active_tab_preserved=True, included_file_index=True)
        self.tex_parity_bibliography(path, bibliography)
        self.tex_parity_tables(TEX_PARITY_SOURCE)
        self.tex_parity_new_tab()
        self.tex_parity_templates(path)
        self.click("editor.source")
        self.key(Key.A)
        self.paste_source(TEX_SOURCE)
        self.key(Key.P, "cmd+alt")
        self.wait("TeX parity restores source and its preview owner", lambda d:
                  d["path"] == str(path) and d["document_kind"] == "Tex"
                  and d["source_fingerprint"] == fingerprint(TEX_SOURCE)
                  and d["preview_tab_id"] == d["active_tab_id"])
        if not explorer:
            self.key(Key.DIGIT_1)
            self.wait("TeX parity restores Explorer visibility", lambda d: not d["explorer_visible"])
        self.key({"Code": 19, "Split": 20, "Preview": 21}[view])
        self.wait("TeX parity restores the original layout", lambda d: d["view_mode"] == view)
        if path.read_text() != TEX_SOURCE or child.read_text() != TEX_PARITY_CHILD \
                or main.read_text() != TEX_PARITY_SOURCE \
                or bibliography.read_text() != TEX_PARITY_BIBLIOGRAPHY:
            raise AssertionError("TeX parity changed a fixture on disk despite disabled autosave")

    def tex_parity_bibliography(self, source, bibliography):
        """Open the real included database through its Subfiles row, then return."""
        from desktop_ui_journeys import fingerprint
        before = self.snapshot()["document"]
        previous_section = before["explorer_maximized"]
        if previous_section not in (None, "Subfiles"):
            self.click("explorer.maximize." + previous_section)
            self.wait("restore all Explorer headers before bibliography navigation",
                      lambda d: d["explorer_maximized"] is None)
        if previous_section != "Subfiles":
            self.click("explorer.maximize.Subfiles")
            self.wait("Subfiles shows its included bibliography", lambda d:
                      d["explorer_maximized"] == "Subfiles")
        self.click("explorer.subfile." + bibliography.name)
        self.wait("included bibliography opens from Subfiles", lambda d:
                  d["path"] == str(bibliography)
                  and d["source_fingerprint"] == fingerprint(TEX_PARITY_BIBLIOGRAPHY)
                  and d["source_bytes"] == len(TEX_PARITY_BIBLIOGRAPHY.encode("utf-8"))
                  and not d["dirty"] and d["active_tab_id"] != before["active_tab_id"])
        self.key(Key.W)
        closed = self.wait("bibliography closes without disturbing the pinned preview", lambda d:
                           d["tabs"] == before["tabs"] and d["path"] != str(bibliography)
                           and d["preview_tab_id"] == before["preview_tab_id"]
                           and d["preview_path"] == before["preview_path"])["document"]
        # Closing selects an adjacent tab, which can be the separate pinned
        # master. Return explicitly to the original editor through its tab.
        if closed["active_tab_id"] != before["active_tab_id"]:
            self.click("tab." + str(before["active_tab_id"]))
        self.wait("closing bibliography restores the TeX source and preview", lambda d:
                  d["path"] == str(source) and tex_source_owner_preserved(d, before)
                  and d["preview_path"] == before["preview_path"])
        if previous_section != "Subfiles":
            self.click("explorer.maximize.Subfiles")
            self.wait("bibliography navigation restores normal Explorer sections",
                      lambda d: d["explorer_maximized"] is None)
            if previous_section is not None:
                self.click("explorer.maximize." + previous_section)
                self.wait("bibliography navigation restores the prior maximized section",
                          lambda d: d["explorer_maximized"] == previous_section)
        if bibliography.read_text() != TEX_PARITY_BIBLIOGRAPHY:
            raise AssertionError("Bibliography navigation changed the database on disk")
        self.record("tex.bibliography_subfile", file=bibliography.name,
                    opened_from_subfiles=True, original_source_restored=True)

    def tex_parity_tables(self, source):
        from desktop_ui_journeys import fingerprint
        from desktop_ui_math_grid_journeys import math_grid_fingerprint
        from desktop_ui_newest_journeys import assert_table_grid_only
        for disposition in ("cancel", "apply"):
            self.click("editor.source")
            self.key(Key.UP, "cmd")
            for _ in range(source.splitlines().index("% table insertion") + 1):
                self.key(Key.DOWN, "none")
            before = self.snapshot()["document"]
            old = {name: target["frame"] for name, target in self.snapshot()["targets"].items()
                   if name.startswith("table.")}
            self.tex_parity_command("New table", "edit.new_table")
            self.wait("New Table opens a native TeX draft", lambda d: d["table_editor_open"])
            self.table_target("table.cell.0.0", previous_frame=old.get("table.cell.0.0"))
            state = self.snapshot()
            assert_table_grid_only(state)
            draft = state["document"]["table_draft"]
            if (draft["math"] is not False or draft["kind"] != "tabular"
                    or [draft["rows"], draft["columns"]] != [2, 2]
                    or draft["fingerprint"] != math_grid_fingerprint([["", ""], ["", ""]])):
                raise AssertionError("New Table chose Typst syntax or a nonempty TeX grid")
            self.click("table.cell.0.0")
            self.wait_target("table.cell.0.0", focused=True)
            self.key(Key.A)
            self.native("text", "Native parity table")
            self.wait("native TeX cell editing changes only the table draft", lambda d:
                      d["table_draft"] is not None and d["table_draft"]["valid"]
                      and d["table_draft"]["fingerprint"] == math_grid_fingerprint(
                          [["Native parity table", ""], ["", ""]])
                      and d["source_fingerprint"] == fingerprint(source))
            if self.capture_review and disposition == "cancel":
                self.capture_viewport("table-editor")
            self.table_target("table." + disposition)
            self.click("table." + disposition)
            self.wait("native TeX table draft closes", lambda d: not d["table_editor_open"])
            if disposition == "cancel":
                self.source_is(source)
                self.stable_state(lambda d: all(d[field] == before[field] for field in
                                  ("active_tab_id", "path", "source_fingerprint", "source_bytes", "revision",
                                   "preview_tab_id", "preview_path")), frames=4)
            else:
                changed = self.wait("New Table applies only to the active TeX source", lambda d:
                                    d["source_fingerprint"] != fingerprint(source)
                                    and d["source_bytes"] > len(source.encode())
                                    and all(d[field] == before[field] for field in
                                            ("active_tab_id", "path", "preview_tab_id", "preview_path")))["document"]
                self.click("editor.source")
                self.key(Key.F)
                self.wait_target("find.query", focused=True)
                self.key(Key.A)
                self.native("text", "Native parity table")
                self.wait("inserted TeX table contains the edited literal cell", lambda d:
                          d["find_selected"] is not None
                          and d["find_query_fingerprint"] == fingerprint("Native parity table")
                          and d["source_fingerprint"] == changed["source_fingerprint"])
                self.click("find.close")
                self.wait("Find closes before TeX table Undo", lambda d: not d["find_visible"])
                self.click("editor.source")
                self.key(Key.Z)
                self.source_is(source)
                self.key(Key.Z, "cmd+shift")
                self.wait("one Redo restores the complete inserted TeX table", lambda d:
                          d["source_fingerprint"] == changed["source_fingerprint"]
                          and d["source_bytes"] == changed["source_bytes"])
                self.key(Key.Z)
                self.source_is(source)
            self.record("tex.new_table", disposition=disposition, kind="tabular",
                        grid=[2, 2], exact_undo=disposition == "apply")

    def tex_parity_new_tab(self):
        from desktop_ui_journeys import fingerprint
        self.click("editor.source")
        before = self.snapshot()["document"]
        self.key(Key.N)  # Cmd+N inherits the active source's language.
        self.wait("New creates a clean blank TeX tab without replacing its pinned preview", lambda d:
                  d["document_kind"] == "Tex" and d["path"] is None and not d["dirty"]
                  and d["tabs"] == before["tabs"] + 1
                  and d["active_tab_id"] != before["active_tab_id"]
                  and d["source_fingerprint"] == fingerprint("") and d["source_bytes"] == 0
                  and not d["modal_open"] and all(d[field] == before[field] for field in
                                               ("preview_tab_id", "preview_path")))
        self.tex_close_created_tab(before, self.snapshot()["document"]["active_tab_id"])
        self.record("tex.new", document_kind="Tex", clean_blank=True,
                    pinned_preview_preserved=True, original_source_restored=True)

    def tex_close_created_tab(self, before, created_id):
        self.key(Key.W)
        self.wait("new TeX tab closes cleanly and preserves the pinned preview", lambda d:
                  not d["modal_open"] and d["tabs"] == before["tabs"]
                  and d["active_tab_id"] != created_id
                  and all(d[field] == before[field] for field in ("preview_tab_id", "preview_path")))
        # Closing selects the left neighbour in tab order, which need not be
        # the source that was active before an appended tab was created.
        self.click("tab." + str(before["active_tab_id"]))
        restored = lambda d: (not d["modal_open"] and tex_source_owner_preserved(d, before)
                              and all(d[field] == before[field] for field in
                                      ("tabs", "preview_tab_id", "preview_path")))
        self.wait("returning to the original TeX tab restores its exact source and caret", restored)
        self.stable_state(restored, frames=4)

    def tex_template_target(self, previous_frame):
        """A just-closed TeX picker must not prove the next picker's language."""
        import time
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline:
            state = self.snapshot()
            target = state["targets"].get("template.selected.tex")
            if (state["document"]["template_picker_open"] and target
                    and target["enabled"] and target["age_ms"] <= 500
                    and target["frame"] != previous_frame):
                return
            time.sleep(0.05)
        raise AssertionError("template picker did not expose a fresh TeX selection")

    def tex_parity_templates(self, path):
        from pathlib import Path
        from desktop_ui_journeys import fingerprint
        formatter = self.snapshot()["document"].get("tex_formatter")
        if formatter not in ("badness", "tex-fmt", "disabled"):
            raise AssertionError("The active TeX formatter observation is unavailable")
        # This checks typed-template ownership, not the selected formatter's
        # output. Manual-save formatting has its own source/tool coverage.
        if formatter != "disabled":
            self.tex_settings([(f'"formatter": "{formatter}"', '"formatter": "disabled"')])
        for disposition in ("cancel", "create"):
            self.click("editor.source")
            before = self.snapshot()["document"]
            previous = self.snapshot()["targets"].get("template.selected.tex", {}).get("frame")
            self.tex_parity_command("New from template", "file.new_from_template")
            self.wait("template picker opens from native TeX source", lambda d: d["template_picker_open"])
            self.tex_template_target(previous)
            self.wait_target("template." + disposition)
            self.click("template." + disposition)
            if disposition == "cancel":
                self.wait("template Cancel preserves TeX source and tab ownership", lambda d:
                          not d["template_picker_open"] and all(d[field] == before[field] for field in
                              ("tabs", "active_tab_id", "path", "source_fingerprint", "source_bytes",
                               "revision", "preview_path", "preview_tab_id")))
            else:
                template = (Path(__file__).resolve().parents[1]
                            / "manual-tests/templates/article.tex").read_text()
                self.wait("TeX template creates a typed TeX tab before any save", lambda d:
                          not d["template_picker_open"] and d["document_kind"] == "Tex"
                          and d["path"] is None and d["tabs"] == before["tabs"] + 1
                          and d["active_tab_id"] != before["active_tab_id"]
                          and d["source_fingerprint"] == fingerprint(template))
                destination = self.directory / "parity-template.tex"
                self.focus_document_window()
                self.click("editor.source")
                self.save_to_fixture(destination)
                self.wait("native Save preserves the template's TeX document type", lambda d:
                          d["path"] == str(destination) and d["document_kind"] == "Tex"
                          and not d["dirty"] and d["source_fingerprint"] == fingerprint(template), timeout=20)
                if destination.read_text() != template:
                    raise AssertionError("Saving a TeX template changed its source")
                self.tex_close_created_tab(before, self.snapshot()["document"]["active_tab_id"])
            self.record("tex.template", disposition=disposition, default_language="Tex",
                        typed_before_save=disposition == "create")
        if formatter != "disabled":
            self.tex_settings([('"formatter": "disabled"', f'"formatter": "{formatter}"')])

    def tex_display_paragraph_regression(self):
        """Real Badness distinguishes a paragraph break from ordinary math lines."""
        for spacing, invalid in [('\n', True), (' \t\n', True), ('', False),
                                 ('%\n', False), ('  % keep readable spacing\n', False)]:
            source = TEX_SOURCE.replace('A sample with $\\alpha + \\alpha$.\n',
                                        '\\[\nx + y\n' + spacing + '\\]\n')
            self.click('editor.source')
            self.key(Key.A)
            self.paste_source(source)
            self.source_is(source)
            self.wait('Badness reports only the actual display-math paragraph issue', lambda d:
                      display_paragraph_result(d, invalid), timeout=30)
            self.stable_state(lambda d: display_paragraph_result(d, invalid), frames=4)
            if invalid and spacing == '\n' and self.capture_review:
                self.capture_viewport('main')
        self.click('editor.source')
        self.key(Key.A)
        self.paste_source(TEX_SOURCE)
        self.source_is(TEX_SOURCE)
        self.wait('Paragraph regression restores clean Badness results', lambda d:
                  d['tex_diagnostics_current'][1] and d['tex_diagnostic_counts'][1] == 0, timeout=30)
        self.record('tex.math_paragraph', real_badness=True, multiline_valid=True,
                    blank_and_whitespace_lines_explained=True, comment_spacing_valid=True,
                    original_source_restored=True)

    def tex_intelligence(self):
        from desktop_ui_journeys import fingerprint
        self.tex_document()
        self.tex_settings([('"english_grammar": false', '"english_grammar": true'),
                           ('"auto_save": true', '"auto_save": false'),
                           ('"build_enabled": true', '"build_enabled": false')])
        self.wait("real TeX providers ready", lambda d: d["texlab_ready"] and d["badness_ready"], timeout=30)
        body = "This is is a sentnce.\n\\[ nonwordxyz + nonwordxyz \\]\n\\[ \\text{This is is readable.} \\]\n$x^{2}$\n\\ref{missing-fixture-label}\n"
        text = TEX_SOURCE.replace("A sample with $\\alpha + \\alpha$.\n", body)
        self.key(Key.A)
        self.paste_source(text)
        self.key(Key.DIGIT_5)
        self.wait("TeX Problems and Harper refresh", lambda d: d["panel"] == "Problems" and not d["writing_pending"] and d["writing_count"] >= 2, timeout=30)
        self.wait("Badness keeps a real reference problem and hides brace-style advice", quiet_badness_result, timeout=30)
        before = self.snapshot()["document"]
        if 4 in before["writing_lines"]:
            raise AssertionError("Harper incorrectly checks TeX display-math identifiers")
        if 5 not in before["writing_lines"]:
            raise AssertionError("Harper misses prose inside TeX math text")
        self.wait_target("problem.0")
        self.double_click("problem.0")
        self.wait("TeX problem navigates to source", lambda d: d["editor_keyboard_focused"] and d["cursor"] is not None)
        self.key(Key.A)
        corrected = TEX_SOURCE
        self.paste_source(corrected)
        stale = self.snapshot()["document"]
        if stale["writing_pending"] and stale["writing_fingerprint"] != before["writing_fingerprint"]:
            raise AssertionError("TeX editing dropped stale Harper diagnostics before replacement")
        if not stale["tex_diagnostics_current"][1] and stale["tex_diagnostic_counts"][1] == 0:
            raise AssertionError("TeX editing dropped stale Badness diagnostics before replacement")
        self.wait("fresh TeX prose replaces stale warnings", lambda d: not d["writing_pending"] and d["writing_count"] == 0, timeout=30)
        self.stable_state(lambda d: d["writing_count"] == 0)
        self.tex_display_paragraph_regression()
        self.key(Key.DIGIT_5)
        self.wait("TeX Problems closes", lambda d: d["panel"] is None)
        self.click("editor.source")
        self.key(Key.A)
        completion_source = "\\documentclass{article}\n\\newcommand{\\journeycommand}{Test}\n\\begin{document}\n\\jour\n\\end{document}"
        self.paste_source(completion_source)
        self.key(Key.UP, "none")
        self.key(Key.RIGHT, "cmd")
        command_end = completion_source.index("\n\\jour\n") + 6
        self.wait("TeX completion caret in document body", lambda d: d["cursor"] == [command_end, command_end])
        self.key(Key.SPACE, "ctrl")
        self.wait("TexLab command completions arrive", lambda d: d["completion_visible"] and d["completion_count"] > 0, timeout=30)
        self.key(Key.TAB, "none")
        completed = completion_source.replace("\\jour\n", "\\journeycommand\n")
        self.source_is(completed)
        self.wait("TeX completion restores source keyboard ownership", lambda d: not d["completion_visible"] and d["editor_keyboard_focused"])
        self.key(Key.Z)
        self.source_is(completion_source)
        self.key(Key.Z, "cmd+shift")
        self.source_is(completed)
        self.key(Key.A)
        self.paste_source(TEX_SOURCE)
        self.tex_settings([('"english_grammar": true', '"english_grammar": false'),
                           ('"auto_save": false', '"auto_save": true'),
                           ('"build_enabled": false', '"build_enabled": true')])

    def tex_reference_hover(self):
        """Exercise Mathtools numbering, native inline hints and TeX tooltip placement."""
        from math import isfinite
        from desktop_ui_journeys import fingerprint

        before = self.snapshot()["document"]
        main = self.directory / "reference-hover.tex"
        child = self.directory / "reference-target.tex"
        section_excerpt = r"""\numberwithin{equation}{section}
\begin{document}
\section{Numbers}
\label{sec:numbers}
\subsection{Equations}
$\Gamma$.
\eqref{eq:visible}. Compare~\ref{eq:visible}.
\ref{eq:hidden}.
\pageref{sec:numbers}. See~\cite{evans-pde}.
\input{reference-target}"""
        source = (r"""% !TEX program = pdflatex
\documentclass{article}
\usepackage{mathtools,hyperref}
\mathtoolsset{showonlyrefs}
""" + section_excerpt + "\n\\end{document}\n")
        visible = r"""\begin{equation}
  \label{eq:visible}
  a = 42
\end{equation}"""
        hidden = r"""\begin{equation}
  \label{eq:hidden}
  b = 20
\end{equation}"""
        main.write_text(source)
        child.write_text(visible + "\n" + hidden + "\n\\bibliographystyle{plain}\n\\bibliography{reference-hover}\n")
        (self.directory / "reference-hover.bib").write_text(
            '@book{evans-pde, author = {Evans, Lawrence C.}, year = {2010}, '
            'title = {Partial Differential Equations}, publisher = {AMS}}\n'
        )

        def choose_number_hints(mode, edits=(), *, reuse_section=False):
            if edits:
                self.tex_settings(edits, leave_open=True)
            else:
                self.settings()
            control = "settings.tex_number_hints." + mode.lower()
            state = self.snapshot()
            target = state["targets"].get(control)
            if (not reuse_section or state["document"]["settings_json"]["visible"]
                    or not target or not target["enabled"] or target["age_ms"] > 500):
                self.setting_section("label numbers", "TeX reference and label numbers")
            self.click(control)
            self.wait(f"TeX label numbers use {mode}", lambda d: d["tex_number_hint_placement"] == mode)
            self.close_settings()

        initial_number_hints = before["tex_number_hint_placement"]
        formatter = before["tex_formatter"]
        disable_formatter = []
        restore_formatter = []
        if formatter != "disabled":
            disable_formatter = [(f'"formatter": "{formatter}"', '"formatter": "disabled"')]
            restore_formatter = [('"formatter": "disabled"', f'"formatter": "{formatter}"')]

        self.open_native_file(main, focus_source=False)
        self.key(Key.P, "cmd+alt")
        self.key(Key.DIGIT_3)
        # Prepare the unchanged-source Save while the PDF and project index build.
        if initial_number_hints != "Inline":
            choose_number_hints("Inline", disable_formatter)
        elif disable_formatter:
            self.tex_settings(disable_formatter)

        numbers = {fingerprint(key): value for key, value in (
            ("eq:visible", fingerprint("1.1")), ("eq:hidden", None),
            ("sec:numbers", fingerprint("1")),
        )}
        fixture = self.wait("numbered and hidden TeX labels follow a real pdfLaTeX build", lambda d:
                  d["path"] == str(main) and d["preview_path"] == str(main)
                  and (d["tex_magic"] or {}).get("engine") == "pdfLaTeX"
                  and d["tex_formatter"] == "disabled"
                  and d["preview_backend"] == "PDFium" and d["preview_pdfium_ready"]
                  and not d["compile_indicator_spinning"] and not d["project_index"]["pending"]
                  and {row["name"]: row["number"] for row in d["project_index"]["labels"]} == numbers,
                  timeout=60)["document"]
        if not fixture["explorer_visible"]:
            self.key(Key.DIGIT_1)
            fixture = self.wait("Explorer opens for the Labels panel", lambda d: d["explorer_visible"])["document"]
        previous = fixture["explorer_maximized"]
        if previous not in (None, "Labels"):
            self.click("explorer.maximize." + previous)
        if self.capture_review and previous != "Labels":
            self.click("explorer.maximize.Contents")
            self.wait("Contents opens for heading tree capture", lambda d: d["explorer_maximized"] == "Contents")
            self.capture_viewport("main")
            self.click("explorer.maximize.Contents")
        if previous != "Labels":
            self.click("explorer.maximize.Labels")
        self.wait("Labels panel contains the compiled equations", lambda d: d["explorer_maximized"] == "Labels")
        for key in ("eq:visible", "eq:hidden"):
            self.wait_target("explorer.labels." + fingerprint(key))
        label = fingerprint("eq:visible")
        disclosure = "explorer.labels.disclosure." + label
        reference = "explorer.labels.reference." + label + ".0"
        self.click(disclosure)
        self.wait_target(reference)
        targets = self.snapshot()["targets"]
        if targets[reference]["y"] <= targets[disclosure]["y"] or targets[reference]["x"] <= targets[disclosure]["x"]:
            raise AssertionError("The expanded reference must be below and indented from its label disclosure")
        if self.capture_review and previous == "Labels":
            self.capture_viewport("main")
        expanded_frame = targets[reference]["frame"]
        self.click(disclosure)

        def reference_collapsed(_):
            current = self.snapshot()
            targets = current["targets"]
            frame = current["document"]["frame"]
            # The inspector retains the most recent target after it stops being drawn.
            return (current["document"]["explorer_maximized"] == "Labels" and frame > expanded_frame
                    and targets.get(disclosure, {}).get("frame") == frame
                    and targets.get(reference, {}).get("frame") != frame)

        self.wait("Closing the label disclosure hides its reference", reference_collapsed)
        self.click("explorer.maximize.Labels")
        self.key(Key.DIGIT_2)
        self.wait("Source is visible for native pointer hovers", lambda d: d["view_mode"] == "Code")

        label_call = r"\label{sec:numbers}"
        equation_call = r"\eqref{eq:visible}"
        reference_call = r"\ref{eq:visible}"
        hidden_call = r"\ref{eq:hidden}"
        expected_inline = {source.index(call) + len(call): fingerprint(number) for call, number in (
            (label_call, "1"), (equation_call, "1.1"), (reference_call, "1.1"),
        )}

        def visible_number_hints(document):
            hints = document["tex_number_hints"]
            return (document["tex_number_hint_placement"] == "Inline"
                    and document["view_mode"] == "Code" and not document["dirty"]
                    and document["source_fingerprint"] == fingerprint(source)
                    and len(hints) == len(expected_inline)
                    and {hint["end"]: hint["number"] for hint in hints} == expected_inline)

        inline = self.wait("Inline number hints show the three compiled numbers", visible_number_hints)
        rectangles = {hint["end"]: hint["rect"] for hint in inline["document"]["tex_number_hints"]}
        for rect in rectangles.values():
            if len(rect) != 4 or not all(isfinite(value) for value in rect) or min(rect[2:]) <= 0:
                raise AssertionError("Inline number hints must have visible bounds")
        eq_rect = rectangles[source.index(equation_call) + len(equation_call)]
        ref_rect = rectangles[source.index(reference_call) + len(reference_call)]
        if abs(eq_rect[1] - ref_rect[1]) > 1 or eq_rect[0] + eq_rect[2] > ref_rect[0]:
            raise AssertionError("Adjacent TeX references must have separate inline hints")
        if self.capture_review:
            self.capture_viewport("main")

        expected_details = {
            source.index(call) + len(call): (kind, fingerprint(text))
            for call, kind, text in (
                (label_call, "label_count", "1 ref"),
                (r"\cite{evans-pde}", "citation", "Evans, 2010"),
                (r"\input{reference-target}", "path", "reference-target.tex"),
            )
        }
        def visible_hints(document):
            return (visible_number_hints(document)
                    and {hint["end"]: (hint["detail"]["kind"], hint["detail"]["text"])
                         for hint in document["tex_inline_hints"]} == expected_details)

        self.wait("Citations, references and resolved paths draw beside their source calls", visible_hints)
        disk_before_save = tex_editor_disk_receipt(main)
        self.key(Key.S)

        def save_keeps_hints(document):
            if not visible_hints(document):
                raise AssertionError("Inline hints changed while Save refreshed the TeX project")
            return ((document["completion_notice"] or "").startswith(f"Saved {main.name}")
                    and tex_editor_disk_receipt(main) != disk_before_save
                    and not document["project_index"]["pending"]
                    and not document["compile_indicator_spinning"])

        self.wait("Saving refreshes the TeX project with all inline hints still visible",
                  save_keeps_hints, timeout=30)

        count_end = source.index(label_call) + len(label_call)
        before_references = self.snapshot()["document"]
        self.click(f"editor.tex_label_refs.{count_end}")
        self.wait("Clicking a count opens that label’s exact references", lambda d:
                  d["explorer_maximized"] == "References"
                  and d["references_query"] == fingerprint("=sec:numbers")
                  and d["source_fingerprint"] == fingerprint(source))
        self.click(f"editor.tex_label_refs.{count_end}")
        self.wait("Clicking the same count restores the previous Explorer", lambda d:
                  d["explorer_maximized"] == before_references["explorer_maximized"]
                  and d["references_query"] == before_references["references_query"])

        # Use line navigation for hover placement. The layout checks above
        # already exercise the incoming wrapping preference.
        def toggle_wrapping(expected):
            self.key(Key.Z, "cmd+alt")
            self.wait("TeX line wrapping changed", lambda d: d["line_wrap"] is expected)

        if before["line_wrap"]:
            toggle_wrapping(False)

        def hover_at(token):
            state = self.tex_editor_caret(source, source.index(token) + 2)
            point = state["targets"].get("editor.caret")
            if (not point or not point["enabled"] or point["age_ms"] > 500
                    or point["frame"] != state["document"]["frame"]
                    or point["viewport"] != state["document"]["viewport"]):
                self.wait_target("editor.caret")
                point = self.snapshot()["targets"]["editor.caret"]
            self.native("move", point["x"], point["y"])
            return point

        self.wait("TexLab serves its symbol tooltip", lambda d: d["texlab_ready"], timeout=30)
        point = hover_at(r"\Gamma")
        compact = self.wait("Gamma opens a native compact symbol tooltip", lambda d:
                            d["native_hover_window"] and d["hover_tooltip_kind"] == "CompactSymbol"
                            and d["hover_tooltip_rect"] and d["hover_tooltip_origin"], timeout=15)["document"]
        _, y, _, height = compact["hover_tooltip_rect"]
        _, origin_y, _, origin_height = compact["hover_tooltip_origin"]
        if not (0 < height < 32 and abs(y - (origin_y + origin_height)) <= 4):
            raise AssertionError("The symbol card is tall or separated from the hovered token")
        if self.capture_review:
            x, y, width, height = compact["hover_tooltip_rect"]
            pointer_x, pointer_y = compact["pointer"]
            self.native("click", x + width / 2 + point["x"] - pointer_x,
                        y + height / 2 + point["y"] - pointer_y)
            self.capture_viewport("diagnostic")
            self.focus_document_window()

        choose_number_hints("Hover", restore_formatter)
        self.wait("Hover mode replaces the inline number hints", lambda d:
                  d["tex_number_hint_placement"] == "Hover" and d["tex_number_hints"] == []
                  and d["tex_formatter"] == formatter)
        # The final input line is below the bounded label-source excerpt.
        section_hover_excerpt = section_excerpt.rsplit("\n", 1)[0]
        for call, path, excerpt, line, number in (
                (equation_call, child, visible, 2, "1.1"),
                (reference_call, child, visible, 2, "1.1"),
                (hidden_call, child, hidden, 6, None),
                (label_call, main, section_hover_excerpt, 8, "1")):
            prefix = f"**{number}**\n\n" if number else ""
            payload = f"{prefix}`{path.name}:{line}`\n\n```tex\n{excerpt}\n```"
            hover_at(call)
            self.wait(f"{call} shows its matching source and available number on hover", lambda d:
                      d["native_hover_window"] and d["hover_tooltip_kind"] == "Markdown"
                      and d["hover_tooltip_fingerprint"] == fingerprint(payload)
                      and d["source_fingerprint"] == fingerprint(source), timeout=15)
        if initial_number_hints != "Hover":
            choose_number_hints(initial_number_hints, reuse_section=True)
            self.wait("Restoring Inline redraws the number hints", visible_number_hints)
        if before["line_wrap"]:
            toggle_wrapping(True)
        self.record("tex.reference_hover", compact_symbol=True, included_source=True,
                    hidden_equation_number=True, expanded_label_reference=True,
                    inline_number_hints=True, hover_number_hints=True)
        self.restore_partial_fixture_tabs(before, [fixture["active_tab_id"]])
        if before["explorer_visible"]:
            if previous:
                self.click("explorer.maximize." + previous)
        else:
            self.key(Key.DIGIT_1)
            self.wait("Reference hover journey restores Explorer visibility", lambda d: not d["explorer_visible"])
        self.key({"Code": 19, "Split": 20, "Preview": 21}[before["view_mode"]])
        self.wait("Reference hover journey restores the original layout", lambda d: d["view_mode"] == before["view_mode"])

    def save_to_fixture(self, destination):
        """Native Save panels choose their own directory; never assume the cwd."""
        self.key(Key.S)
        self.wait_native_button("Save", require_enabled=False)
        self.key(Key.G, "cmd+shift")
        self.wait_native_path_entry()
        self.key(Key.A)
        self.native("text", str(destination.parent))
        self.key(Key.RETURN, "none")
        self.wait_native_button("Save", require_enabled=False)
        self.native("ax-set-text", destination.name)
        self.wait_native_button("Save")
        self.native("ax-press-title", "Save")

    def tex_save(self):
        import time
        self.tex_document()
        self.tex_settings([('"auto_save": true', '"auto_save": false'),
                           ('"formatter": "badness"', '"formatter": "disabled"')])
        self.key(Key.N)
        self.wait("new TeX save starts with an empty untyped document", lambda d: d["path"] is None and d["source_bytes"] == 0)
        self.click("editor.source")
        self.paste_source(TEX_SOURCE)
        destination = self.directory / "saved.tex"
        self.save_to_fixture(destination)
        self.wait("Save accepts TeX extension and clears dirty state", lambda d: d["path"] == str(destination) and not d["dirty"], timeout=15)
        self.source_is(TEX_SOURCE)
        if destination.read_text() != TEX_SOURCE:
            raise AssertionError("TeX Save wrote different contents")
        self.key(Key.DOWN, "cmd")
        self.native("text", "% saved edit")
        edited = TEX_SOURCE + "% saved edit"
        self.source_is(edited)
        self.key(Key.S)
        self.wait("TeX manual Save finishes", lambda d: not d["dirty"], timeout=15)
        if destination.read_text() != edited:
            raise AssertionError("TeX manual Save lost the last edit")
        self.key(Key.W)
        self.wait("saved TeX tab closes without a discard prompt", lambda d: d["path"] != str(destination) and not d["modal_open"])
        self.open_native_file(destination)
        self.source_is(edited)
        # TeX uses its single engine gear for both building and saving a PDF.
        # Pin this tab so an aggregate run cannot build a previous Typst entry.
        self.key(Key.P, "cmd+alt")
        self.key(Key.DIGIT_3)
        self.wait("saved TeX owns the PDFium preview", lambda d: d["preview_path"] == str(destination) and d["preview_tab_id"] == d["active_tab_id"] and d["preview_backend"] == "PDFium" and d["preview_pdfium_ready"] and not d["compile_indicator_spinning"], timeout=60)
        pdf_path = destination.with_suffix(".pdf")
        if pdf_path.exists():
            raise AssertionError("background TeX preview unexpectedly saved a public PDF")
        self.wait_target("build.preview")
        pdf_button = self.snapshot()["targets"].get("build.pdf")
        if pdf_button and pdf_button["age_ms"] <= 500:
            raise AssertionError("TeX exposed a separate PDF button")
        self.click("build.preview")
        self.wait("TeX gear commits an adjacent PDF", lambda d: d["pdf_output_state"] == "Saved" and not d["pdf_output_pending"] and str(d["pdf_output_revision"]) == d["revision"], timeout=60)
        first_pdf = pdf_path.read_bytes()
        if not first_pdf.startswith(b"%PDF-"):
            raise AssertionError("TeX gear produced no public PDF")
        first_mtime = pdf_path.stat().st_mtime_ns
        self.key(Key.R, "cmd+shift")
        self.wait("TeX live compilation pauses", lambda d: d["compilation_paused"] and not d["compile_indicator_spinning"])
        self.click("editor.source")
        self.key(Key.A)
        paused_source = edited.replace("A sample with", "A fresh manually compiled sample with")
        self.paste_source(paused_source)
        self.wait("paused TeX edit marks PDF stale", lambda d: d["compilation_paused"] and d["pdf_output_state"] == "Stale" and not d["pdf_output_pending"])
        self.stable_state(lambda d: d["compilation_paused"] and not d["compile_indicator_spinning"] and pdf_path.read_bytes() == first_pdf and pdf_path.stat().st_mtime_ns == first_mtime)
        self.click("build.preview")
        self.wait("TeX manual gear rebuilds while remaining paused", lambda d: d["compilation_paused"] and d["pdf_output_state"] == "Saved" and not d["pdf_output_pending"] and not d["compile_indicator_spinning"] and str(d["pdf_output_revision"]) == d["revision"], timeout=60)
        fresh_pdf = pdf_path.read_bytes()
        if not fresh_pdf.startswith(b"%PDF-") or fresh_pdf == first_pdf:
            raise AssertionError("paused TeX gear did not save the changed document")
        if destination.read_text() != edited:
            raise AssertionError("TeX build unexpectedly saved unsaved source changes")
        self.source_is(paused_source)
        self.key(Key.R, "cmd+shift")
        self.wait("TeX live compilation resumes only on request", lambda d: not d["compilation_paused"])
        self.click("editor.source")
        self.key(Key.A)
        self.paste_source(edited)
        self.tex_settings([('"auto_save": false', '"auto_save": true'),
                           ('"formatter": "disabled"', '"formatter": "badness"')])
