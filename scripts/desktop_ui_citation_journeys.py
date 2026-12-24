"""Citation review/import through native input with deterministic offline metadata."""
from pathlib import Path
import re
import time
from desktop_ui_keys import Key

CITATION_JOURNEYS = ('citation_import',)
CITATION_DOI = '10.5555/tiptoptyp-desktop-test'
CITATION_SEARCH = 'Tiptoptyp paper discovery fixture'
CITATION_METADATA = ('@article{Desktop2026,\n  title = {A deterministic metadata fixture},\n'
                     '  author = {Example, Alice},\n  year = {2026},\n'
                     '  doi = {10.5555/tiptoptyp-desktop-test}\n}\n')
CITATION_RIS = ('TY  - JOUR\nTI  - A downloaded citation fixture\nAU  - Example, Alice\n'
                'PY  - 2026\nJO  - Fixture Journal\nDO  - 10.5555/tiptoptyp-desktop-test\nER  -\n')
CITATION_RIS_KEY = 'paperbf3f7e85f7'
CITATION_CANONICAL_KEY = 'example2026ADownloaded'
CITATION_RIS_BIBTEX = (f'@article{{{CITATION_RIS_KEY},\n  title = {{A downloaded citation fixture}},\n'
                       '  author = {Example, Alice},\n  year = {2026},\n  journal = {Fixture Journal},\n'
                       '  doi = {10.5555/tiptoptyp-desktop-test}\n}')
CITATION_EDITED = CITATION_RIS_BIBTEX.replace('A downloaded citation fixture', 'The reviewed title')
CITATION_EXISTING = '@article{Existing2020, title={Existing entry}, year={2020}}\n'
CITATION_SOURCE = 'See CITATION here.\n#bibliography("references.bib")\n'
CITATION_KEY = 'Reviewed2026+'
CITATION_IMPORTED = CITATION_EDITED.replace(CITATION_RIS_KEY, CITATION_KEY, 1)
CITATION_APPLIED = CITATION_SOURCE.replace('CITATION', '#cite(label("Reviewed2026+"))')


def citation_state(document):
    state = document.get('citation')
    required = {'visible', 'busy', 'review', 'completed', 'query_fingerprint',
                'destination_fingerprint', 'key_fingerprint', 'bibtex_fingerprint',
                'insert', 'added', 'error'}
    if (not isinstance(state, dict) or not required.issubset(state)
            or any(type(state.get(key)) is not bool for key in
                   ('visible', 'busy', 'review', 'completed', 'insert'))
            or state['busy'] and not state['visible']
            or state['completed'] and not state['review']):
        raise AssertionError('Citation import inspection is missing or malformed')
    for key in ('query_fingerprint', 'destination_fingerprint', 'key_fingerprint', 'bibtex_fingerprint'):
        value = state[key]
        if (state['visible'] or value is not None) and (not isinstance(value, str) or re.fullmatch(r'[0-9a-f]{16}', value) is None):
            raise AssertionError('Citation field fingerprint is invalid')
    if state['added'] is not None and type(state['added']) is not bool:
        raise AssertionError('Citation result status is invalid')
    if state['completed'] != (state['added'] is not None):
        raise AssertionError('Citation completion status is incomplete')
    if state['error'] is not None and (not isinstance(state['error'], str) or not state['error'].strip()):
        raise AssertionError('Citation error inspection is invalid')
    if not state['visible'] and (state['busy'] or state['review'] or state['completed'] or state['insert']):
        raise AssertionError('Closed citation dialog retains active review state')
    return state


def citation_review(document):
    state = citation_state(document)
    if state['visible'] and not state['busy'] and state['error']:
        raise AssertionError('Citation lookup failed: ' + state['error'])
    return state['visible'] and not state['busy'] and state['review'] and not state['completed']


def citation_results(document, query, source, count):
    from desktop_ui_journeys import fingerprint
    state = citation_state(document)
    if state['visible'] and not state['busy'] and state['error']:
        raise AssertionError('Paper search failed: ' + state['error'])
    return (state['visible'] and not state['busy'] and not state['review']
            and state.get('phase') == 'results' and state.get('source') == source
            and type(state.get('results_count')) is int and state['results_count'] == count
            and state['query_fingerprint'] == fingerprint(query))


def citation_owner_unchanged(document, before):
    return all(document[key] == before[key] for key in
               ('path', 'source_fingerprint', 'source_bytes', 'tabs', 'active_tab_id',
                'preview_tab_id', 'preview_path'))


def citation_artifact(path, original):
    """Require preservation plus the reviewed fields, never merely a success flag."""
    if not path.is_file() or not 0 < path.stat().st_size <= 1_000_000:
        raise AssertionError('Citation import did not produce a bounded bibliography')
    content = path.read_text(encoding='utf-8')
    if (not content.startswith(original) or content.count('@article{') != 2
            or CITATION_IMPORTED not in content):
        raise AssertionError('Citation import failed to preserve the bibliography or reviewed fields')
    return content


class CitationJourneys:
    def open_citation_import(self):
        self.focus_document_window()
        self.palette_open()
        palette = self.palette_query('Import citation')
        selected = palette['palette_selected']
        if selected is None or selected not in palette['palette_enabled']:
            raise AssertionError('Citation import palette command is unavailable')
        self.key(Key.RETURN, 'none')
        self.wait('Citation import opens from the real palette', lambda d:
                  not d['palette_visible'] and citation_state(d)['visible'])
        self.wait_target('citation.query', focused=True)

    def citation_app_switch(self, before, previous_windows):
        from desktop_ui_journeys import fingerprint

        def key_window():
            return self.native('ax-dialog-state')['focused_window'].get('title')

        if key_window() != 'Import Citation':
            raise AssertionError('Import Citation did not own the initial native key window')
        added = set(self.native('onscreen-windows')['windows']) - previous_windows
        if len(added) != 1:
            raise AssertionError('Could not identify the exact citation window in WindowServer')
        popup, = added

        finder = self.native('finder')['pid']
        deadline = time.monotonic() + 2
        while self.native('foreground')['pid'] != finder:
            if time.monotonic() >= deadline:
                raise AssertionError('Finder did not become foreground')
            time.sleep(.04)
        time.sleep(.1)  # Let AppKit process the deactivation before observing.
        for _ in range(3):
            if popup in self.native('onscreen-windows')['windows']:
                raise AssertionError('Import Citation remained on-screen after switching apps')
            if self.native('foreground')['pid'] != finder:
                raise AssertionError('Finder lost foreground while the citation was suspended')
            time.sleep(.05)

        # Activate the application without raising its citation window or
        # re-focusing the field, so the product must restore keyboard routing.
        self.native('activate-app')
        self.wait_target('citation.query', focused=True)
        if key_window() != 'Import Citation' or popup not in self.native('onscreen-windows')['windows']:
            raise AssertionError('The citation window did not return as the native key window')
        self.wait('The same citation draft and source survive the app switch', lambda d:
                  citation_owner_unchanged(d, before) and citation_state(d)['phase'] == 'query'
                  and citation_state(d)['query_fingerprint'] == fingerprint(CITATION_DOI))
        self.record('citation.app_switch', window=popup, background_samples=3)

    def citation_type(self, target, value, field, *, focused=False):
        from desktop_ui_journeys import fingerprint
        if not focused:
            self.click(target)
            self.wait_target(target, focused=True)
        self.key(Key.A)
        def received():
            self.wait('Citation field receives the exact native input', lambda d:
                      citation_state(d)[field] == fingerprint(value))
        if '\n' in value or '\r' in value:
            self.paste_source(value, check=received)
        else:
            self.native('text', value)
            received()

    def open_citation_file(self, path):
        self.click('citation.open_file')
        self.wait_native_button('Open', require_enabled=False)
        self.key(Key.G, 'cmd+shift')
        self.wait_native_path_entry()
        self.key(Key.A)
        self.native('text', str(path))
        self.key(Key.RETURN, 'none')
        self.wait_native_button('Open')
        self.native('ax-press-title', 'Open')

    def citation_import(self):
        from desktop_ui_journeys import fingerprint
        self.focus_document_window()
        before = self.snapshot()['document']
        if before['source_fingerprint'] != fingerprint(CITATION_SOURCE):
            raise AssertionError('The citation journey did not receive its exact source fixture')
        path = self.directory / 'references.bib'
        if path.read_text(encoding='utf-8') != CITATION_EXISTING:
            raise AssertionError('Citation fixture bibliography was not prepared exactly')
        bibtex_file = self.directory / 'citation-metadata.bib'
        ris_file = self.directory / 'downloaded-citation.ris'
        ris_file.write_text(CITATION_RIS, encoding='utf-8')
        unchanged = lambda d: citation_owner_unchanged(d, before)
        previous_windows = set(self.native('onscreen-windows')['windows'])
        self.open_citation_import()
        self.citation_type('citation.query', CITATION_DOI, 'query_fingerprint', focused=True)
        self.citation_app_switch(before, previous_windows)
        self.key(Key.RETURN, 'none')
        self.wait('A DOI goes directly to reviewed metadata', lambda d:
                  citation_review(d) and citation_state(d)['provider'] == 'Crossref BibTeX'
                  and citation_state(d)['bibtex_fingerprint'] == fingerprint(CITATION_METADATA.strip())
                  and unchanged(d))
        self.key(Key.DELETE, 'none')
        self.wait('Backspace returns to the original DOI query', lambda d:
                  citation_state(d)['visible'] and citation_state(d)['phase'] == 'query'
                  and citation_state(d)['query_fingerprint'] == fingerprint(CITATION_DOI))
        self.open_citation_file(bibtex_file)
        self.wait('The native file picker loads the selected BibTeX for review', lambda d:
                  citation_review(d) and citation_state(d)['provider'] == 'BibTeX file'
                  and citation_state(d)['bibtex_fingerprint'] == fingerprint(CITATION_METADATA.strip())
                  and unchanged(d))
        self.key(Key.W)
        self.wait('Cmd+W closes only citation import without editing source', lambda d:
                  not citation_state(d)['visible'] and unchanged(d))
        if path.read_text(encoding='utf-8') != CITATION_EXISTING:
            raise AssertionError('Closing citation import modified its destination')
        self.record('citation.close_preserves_owner', source_fingerprint=before['source_fingerprint'])

        self.click('editor.source')
        self.key(Key.UP)
        self.repeat_key(Key.RIGHT, 4)
        self.repeat_key(Key.RIGHT, 8, 'shift')
        self.wait('The original citation placeholder is selected', lambda d:
                  sorted(d['cursor']) == [4, 12] and unchanged(d))
        self.open_citation_import()
        self.citation_type('citation.query', CITATION_SEARCH, 'query_fingerprint', focused=True)
        self.click('citation.source')
        self.click('citation.source_publisher')
        self.click('citation.lookup')
        self.wait('Paper search shows two ranked results with Publisher selected', lambda d:
                  citation_results(d, CITATION_SEARCH, 'Publisher', 2) and unchanged(d), timeout=15)
        self.click('citation.paper_link.1')
        launch_receipt = self.directory / 'citation-opened-url'
        self.wait('The DOI link starts the browser launcher and preserves search results', lambda d:
                  launch_receipt.is_file()
                  and launch_receipt.read_text(encoding='utf-8').strip() == f'https://doi.org/{CITATION_DOI}'
                  and citation_results(d, CITATION_SEARCH, 'Publisher', 2) and unchanged(d))
        self.click('citation.paper.1')
        self.wait('The second paper opens its exact Publisher review', lambda d:
                  citation_review(d) and citation_state(d)['provider'] == 'Publisher BibTeX'
                  and citation_state(d)['bibtex_fingerprint'] == fingerprint(CITATION_METADATA.strip())
                  and unchanged(d))
        self.click('citation.back')
        self.wait('Back preserves the ranked results, query and source choice', lambda d:
                  citation_results(d, CITATION_SEARCH, 'Publisher', 2) and unchanged(d))
        self.click('citation.source')
        self.click('citation.source_zbmath')
        self.wait('Changing the export source preserves the ranked results', lambda d:
                  citation_results(d, CITATION_SEARCH, 'zbMATH', 2) and unchanged(d))
        self.click('citation.paper.1')
        reviewed = self.wait('The chosen paper opens its editable zbMATH review', lambda d:
                             citation_review(d) and citation_state(d)['provider'] == 'zbMATH BibTeX'
                             and unchanged(d), timeout=15)['document']
        if citation_state(reviewed)['bibtex_fingerprint'] != fingerprint(CITATION_METADATA.strip()):
            raise AssertionError('Citation review differs from the parsed metadata fixture')
        self.record('citation.paper_search', results=2, selected_index=1, sources=['Publisher', 'zbMATH'])
        self.click('citation.back')
        self.wait('The selected search results remain available for file import', lambda d:
                  citation_results(d, CITATION_SEARCH, 'zbMATH', 2) and unchanged(d))
        self.open_citation_file(ris_file)
        self.wait('The selected RIS becomes the expected editable BibTeX entry', lambda d:
                  citation_review(d) and citation_state(d)['provider'] == 'RIS file'
                  and citation_state(d)['key_fingerprint'] == fingerprint(CITATION_CANONICAL_KEY)
                  and citation_state(d)['bibtex_fingerprint'] == fingerprint(CITATION_RIS_BIBTEX)
                  and unchanged(d), timeout=15)
        self.click('citation.canonical_key')
        self.wait('Turning off canonical keys restores the export key', lambda d:
                  citation_state(d)['key_fingerprint'] == fingerprint(CITATION_RIS_KEY))
        self.click('citation.canonical_key')
        self.wait('Turning on canonical keys restores the generated key', lambda d:
                  citation_state(d)['key_fingerprint'] == fingerprint(CITATION_CANONICAL_KEY))
        self.record('citation.file_import_review', formats=['BibTeX', 'RIS'])
        self.citation_type('citation.key', CITATION_KEY + 'x', 'key_fingerprint')
        self.key(Key.DELETE, 'none')
        self.wait('Backspace edits the focused citation key without navigating back', lambda d:
                  citation_review(d)
                  and citation_state(d)['key_fingerprint'] == fingerprint(CITATION_KEY)
                  and unchanged(d))
        self.citation_type('citation.bibtex', CITATION_EDITED, 'bibtex_fingerprint')
        self.key(Key.RETURN, 'shift')
        self.wait('Shift+Enter inserts a BibTeX newline without importing', lambda d:
                  citation_review(d)
                  and citation_state(d)['bibtex_fingerprint'] == fingerprint(CITATION_EDITED + '\n')
                  and unchanged(d))
        self.copy_with_receipt(CITATION_IMPORTED, lambda: self.click('citation.copy'))
        if path.read_text(encoding='utf-8') != CITATION_EXISTING:
            raise AssertionError('Copy BibTeX modified the bibliography')
        self.click('citation.bibtex')
        self.wait_target('citation.bibtex', focused=True)
        self.key(Key.RETURN, 'none')
        self.wait('Enter imports the edited BibTeX and replaces only selected text', lambda d:
                  citation_state(d)['completed'] and citation_state(d)['added'] is True
                  and citation_state(d)['error'] is None
                  and d['source_fingerprint'] == fingerprint(CITATION_APPLIED)
                  and d['tabs'] == before['tabs'] and d['active_tab_id'] == before['active_tab_id']
                  and d['preview_tab_id'] == before['preview_tab_id'], timeout=15)
        citation_artifact(path, CITATION_EXISTING)
        self.record('citation.imported_reviewed_entry', source_fingerprint=fingerprint(CITATION_APPLIED))
        self.key(Key.ESCAPE, 'none')
        self.wait('Escape closes completed citation review', lambda d: not citation_state(d)['visible'])
        self.click('editor.source')
        self.key(Key.Z)
        self.wait('One native Undo restores the complete original selection and source', lambda d:
                  unchanged(d) and not citation_state(d)['visible'])
        citation_artifact(path, CITATION_EXISTING)
        if (bibtex_file.read_text(encoding='utf-8') != CITATION_METADATA
                or ris_file.read_text(encoding='utf-8') != CITATION_RIS):
            raise AssertionError('Citation import changed a publisher export file')
        self.record('citation.complete', source_fingerprint=before['source_fingerprint'])
