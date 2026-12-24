"""Native TeX refactoring uses real menus and a review before source changes."""
import math
import sys
import time
from desktop_ui_keys import Key

TEX_REFACTOR_JOURNEYS = ('tex_refactor',)
REFACTOR_OWNER_FIELDS = ('path', 'document_kind', 'tabs', 'active_tab_id',
                         'preview_tab_id', 'preview_path', 'workspace_root_fingerprint')
REFACTOR_PHASES = ('closed', 'naming', 'reviewing', 'rejected', 'stale')

REFACTOR_SOURCE = (
    '% café α\n'
    '\\documentclass{article}\n'
    '\\newcommand{\\sq}[1]{#1^2}\n'
    '\\newcommand{\\term}{\\alpha}\n'
    '\\begin{document}\n'
    '\\section{Native labels}\n'
    'Ordinary prose.\n'
    '$\\sq{ab}_i + a^\\sq{xy}$\n'
    '$\\term x_i$\n'
    '$a^{x_i+\\alpha}+z$\n'
    '$B^s_{p,1}+B^t_{q,1}$\n'
    '$B^s_{p,q}$\n'
    '% Protected \\sq{comment}\n'
    '\\verb|\\sq{raw}|\n'
    '\\end{document}\n'
)
REFACTOR_SENTINEL = '% native refactor undo sentinel\n'
REFACTOR_WORKING = REFACTOR_SOURCE + REFACTOR_SENTINEL
REFACTOR_INLINE = REFACTOR_WORKING.replace(r'\sq{ab}_i', r'ab^2_i', 1)
REFACTOR_ALL = REFACTOR_INLINE.replace(r'a^\sq{xy}', 'a^xy^2', 1)
REFACTOR_BOUNDARY = REFACTOR_WORKING.replace(r'\term x_i', r'\alpha x_i', 1)
REFACTOR_LABEL = REFACTOR_WORKING.replace(
    r'\section{Native labels}', r'\section{Native labels}\label{sec:1}', 1)
REFACTOR_THEOREM = REFACTOR_WORKING.replace(
    r'\begin{document}', '\\newtheorem{result}{Theorem}\n\\begin{document}', 1).replace(
    'Ordinary prose.', 'Ordinary prose.\n\\begin{result}\nThe result has no label.\n\\end{result}', 1)
REFACTOR_THEOREM_LABEL = REFACTOR_THEOREM.replace(
    r'\begin{result}', r'\begin{result}\label{thm:1}', 1)
REFACTOR_FRAGMENT = 'B^s_{p,1}'
REFACTOR_DEFAULT_DEFINITION = r'\newcommand{\newmacro}{B^s_{p,1}}'
REFACTOR_NAMED_DEFINITION = r'\newcommand{\besov}{B^s_{p,1}}'
REFACTOR_ONE_ARGUMENT = r'\newcommand{\besov}[1]{B^#1_{p,1}}'
REFACTOR_DEFINITION = r'\newcommand{\besov}[2]{B^#1_{#2,1}}'
REFACTOR_EXTRACTED = (REFACTOR_WORKING.replace(REFACTOR_FRAGMENT, r'\besov{s}{p}', 1)
                      .replace('B^t_{q,1}', r'\besov{t}{q}', 1)
                      .replace(r'\begin{document}', REFACTOR_DEFINITION + '%\n\\begin{document}', 1))


def refactor_state(document):
    state = document.get('tex_refactor')
    if (not isinstance(state, dict) or state.get('phase') not in REFACTOR_PHASES
            or any(type(state.get(key)) is not bool for key in ('visible', 'current'))):
        raise AssertionError('TeX refactoring lifecycle inspection is unavailable')
    if state['visible'] is not (state['phase'] != 'closed'):
        raise AssertionError('TeX refactoring visibility disagrees with its phase')
    if state['current'] is not (state['phase'] not in ('closed', 'stale')):
        raise AssertionError('TeX refactoring source ownership disagrees with its phase')
    if 'comparison' not in state:
        raise AssertionError('TeX refactoring comparison inspection is unavailable')
    comparison = state['comparison']
    if state['phase'] == 'reviewing':
        if (not isinstance(comparison, dict)
                or any(not isinstance(comparison.get(key), str) or not comparison[key]
                       for key in ('before', 'after'))
                or type(comparison.get('occurrences')) is not int or comparison['occurrences'] <= 0):
            raise AssertionError('TeX refactoring comparison inspection is unavailable')
    elif comparison is not None:
        raise AssertionError('Only a TeX refactoring review may expose a comparison')
    return state


def refactor_source(document, owner, source):
    from desktop_ui_journeys import fingerprint
    for field in REFACTOR_OWNER_FIELDS:
        if field not in document or field not in owner:
            raise AssertionError('TeX refactoring source inspection is missing ' + field)
    return (all(type(document[field]) is type(owner[field]) and document[field] == owner[field]
                for field in REFACTOR_OWNER_FIELDS)
            and document.get('source_fingerprint') == fingerprint(source)
            and type(document.get('source_bytes')) is int
            and document['source_bytes'] == len(source.encode('utf-8')))


def refactor_review(document, owner, before, after, occurrences):
    from desktop_ui_journeys import fingerprint
    state = refactor_state(document)
    for item in (document, owner):
        if not isinstance(item.get('revision'), str) or type(item.get('dirty')) is not bool:
            raise AssertionError('TeX refactoring revision or dirty inspection is unavailable')
    return (state['phase'] == 'reviewing' and refactor_source(document, owner, before)
            and document.get('revision') == owner.get('revision')
            and document.get('dirty') is owner.get('dirty')
            and state['comparison']['before'] == fingerprint(before)
            and state['comparison']['after'] == fingerprint(after)
            and state['comparison']['occurrences'] == occurrences)


def refactor_draft(document, definition, has_error=False):
    from desktop_ui_journeys import fingerprint
    state = refactor_state(document)
    if state['phase'] != 'naming':
        return False
    draft = state.get('draft')
    if (not isinstance(draft, dict) or not isinstance(draft.get('definition'), str)
            or type(draft.get('has_error')) is not bool):
        raise AssertionError('TeX command definition inspection is unavailable')
    return draft['definition'] == fingerprint(definition) and draft['has_error'] is has_error


def refactor_controls(snapshot, *, accepted):
    """Diff/footer controls must belong to one fresh native child pass."""
    names = ('tex_refactor.accept', 'tex_refactor.cancel')
    if accepted:
        names += ('tex_refactor.diff',)
    controls = [snapshot.get('targets', {}).get(name) for name in names]
    if any(not isinstance(target, dict) for target in controls):
        return False
    for target in controls:
        if (type(target.get('age_ms')) not in (int, float) or not 0 <= target['age_ms'] <= 500
                or type(target.get('frame')) is not int or target['frame'] < 0
                or not isinstance(target.get('viewport'), str) or not target['viewport']
                or any(type(target.get(key)) not in (int, float) or not math.isfinite(target[key])
                       for key in ('x', 'y', 'width', 'height'))
                or target['width'] <= 0 or target['height'] <= 0):
            return False
    accept = controls[0]
    return (accept.get('enabled') is accepted and controls[1].get('enabled') is True
            and all(target['frame'] == accept['frame'] and target['viewport'] == accept['viewport']
                    for target in controls)
            and accept['viewport'] != snapshot.get('document', {}).get('viewport')
            and (not accepted or controls[2].get('enabled') is True))


def refactor_selection_point(snapshot, start, end):
    """Use geometry from the exact keyboard-created source selection."""
    document = snapshot['document']
    if sorted(document['cursor']) != [start, end] or not document['editor_keyboard_focused']:
        raise AssertionError('TeX refactoring menu needs its exact focused selection')
    caret, editor = [snapshot.get('targets', {}).get(name)
                     for name in ('editor.ime_cursor', 'editor.source')]
    if any(not target or target.get('enabled') is not True
           or target.get('age_ms', 501) > 500 or target.get('frame') != document['frame']
           for target in (caret, editor)):
        raise AssertionError('TeX selection hit geometry is missing or stale')
    if caret.get('viewport') != editor.get('viewport'):
        raise AssertionError('TeX selection belongs to another viewport')
    if any(type(target.get(key)) not in (int, float) or not math.isfinite(target[key])
           for target, keys in ((caret, ('x', 'y')), (editor, ('x', 'y', 'width', 'height')))
            for key in keys) or editor['width'] <= 0 or editor['height'] <= 0:
        raise AssertionError('TeX selection hit geometry is invalid')
    x, y = caret['x'] - 5, caret['y']
    if not (editor['x'] - editor['width'] / 2 + 1 <= x <= editor['x'] + editor['width'] / 2 - 1
            and editor['y'] - editor['height'] / 2 <= y <= editor['y'] + editor['height'] / 2):
        raise AssertionError('TeX selection point is outside the visible editor')
    return x, y


class TexRefactorJourneys:
    def refactor_cursor(self, source, start, end=None):
        def wait_caret(first, last):
            self.wait('Native keys reach the expected TeX refactor caret', lambda d:
                      d['editor_keyboard_focused'] and d['cursor'][0] == d['cursor'][1]
                      and first <= d['cursor'][0] <= last)

        self.click('editor.source')
        self.key(Key.UP, 'cmd')
        wait_caret(0, 0)
        # The fixture has short, unwrapped rows. Acknowledge each move before
        # posting the next one so a dropped event cannot select another command.
        row_start = 0
        for row in source.split('\n'):
            row_end = row_start + len(row)
            if row_start:
                self.key(Key.DOWN, 'none')
                wait_caret(row_start, row_end)
            if start <= row_end:
                break
            row_start = row_end + 1
        if row_start:
            self.key(Key.LEFT, 'cmd')
            wait_caret(row_start, row_start)
        for offset in range(row_start + 1, start + 1):
            self.key(Key.RIGHT, 'none')
            wait_caret(offset, offset)
        if end is not None:
            for offset in range(start + 1, end + 1):
                self.key(Key.RIGHT, 'shift')
                self.wait('Native keys extend the TeX fragment selection', lambda d:
                          d['editor_keyboard_focused'] and sorted(d['cursor']) == [start, offset])

    def open_refactor_menu(self, source, start, end=None):
        self.refactor_cursor(source, start, end)
        owner = self.snapshot()['document']
        self.wait_target('editor.ime_cursor' if end is not None else 'editor.caret')
        if end is None:
            self.right_click('editor.caret')
        else:
            self.right_click_at(*refactor_selection_point(self.snapshot(), start, end))
        return owner

    def refactor_menu(self, action, source, start, end=None):
        owner = self.open_refactor_menu(source, start, end)
        self.wait_target('tex_refactor.' + action)
        if self.capture_review and action == 'inline_all':
            self.capture_viewport('popup')
        self.click('tex_refactor.' + action)
        return owner

    def refactor_action_absent(self, action, source, caret):
        owner = self.open_refactor_menu(source, caret)
        self.wait_target('menu.Undo')
        targets = self.snapshot()['targets']
        menu = targets['menu.Undo']
        candidate = targets.get('tex_refactor.' + action)
        if candidate and candidate['viewport'] == menu['viewport'] and candidate['frame'] == menu['frame']:
            raise AssertionError(f'TeX menu offered an unavailable {action} action')
        self.key(Key.ESCAPE, 'none')
        self.wait('Closing the context menu leaves the refactoring review closed and source unchanged', lambda d:
                  refactor_state(d)['phase'] == 'closed' and d['revision'] == owner['revision'])

    def wait_refactor_controls(self, *, accepted):
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline:
            state = self.snapshot()
            if refactor_controls(state, accepted=accepted):
                return state
            time.sleep(.05)
        raise AssertionError('TeX refactor controls did not belong to one fresh child frame')


    def tex_refactor(self):
        """Atomic TeX edits require exact previews and the original source owner."""
        before = self.snapshot()['document']
        auto_save = before['auto_save']
        if auto_save:
            self.tex_settings([('"auto_save": true', '"auto_save": false')])
        path = self.directory / 'refactor-native.tex'
        if path.exists():
            raise AssertionError('TeX refactor fixture must use its own new file')
        path.write_text(REFACTOR_SOURCE, encoding='utf-8')
        self.open_native_file(path)
        self.source_is(REFACTOR_SOURCE)
        self.key(Key.DOWN, 'cmd')
        self.wait('Sentinel insertion owns the collapsed document-end caret', lambda d:
                  d['cursor'] == [len(REFACTOR_SOURCE), len(REFACTOR_SOURCE)]
                  and d['editor_keyboard_focused'])
        # Insert only the marker as one acknowledged paste transaction; the
        # already loaded file remains the independent history/disk baseline.
        self.paste_source(REFACTOR_SENTINEL, check=lambda: self.source_is(REFACTOR_WORKING))
        owner = self.snapshot()['document']

        def current(document, source=REFACTOR_WORKING):
            return refactor_source(document, owner, source)

        def closed(document, source=REFACTOR_WORKING):
            return current(document, source) and refactor_state(document)['phase'] == 'closed'

        def expect_review(admitted, source, after, occurrences):
            self.wait('TeX refactor displays the exact unchanged source and proposed full diff', lambda d:
                      refactor_review(d, admitted, source, after, occurrences))
            self.wait_refactor_controls(accepted=True)

        def review(action, after, caret, occurrences, source=REFACTOR_WORKING):
            admitted = self.refactor_menu(action, source, caret)
            expect_review(admitted, source, after, occurrences)
            return admitted

        def accept_and_undo(after, source=REFACTOR_WORKING, *, keyboard=False):
            if keyboard:
                self.key(Key.RETURN, 'none')
            else:
                self.click('tex_refactor.accept')
            self.wait('Accept applies one TeX source transaction to the original owner', lambda d:
                      closed(d, after) and d['editor_keyboard_focused'] and d['dirty'])
            self.key(Key.Z)
            self.wait('One Undo restores the full original TeX source including the earlier edit',
                      lambda d: closed(d, source))
            self.key(Key.Z, 'cmd+shift')
            self.wait('One Redo restores the complete TeX refactoring', lambda d: closed(d, after))
            self.key(Key.Z)
            self.wait('Final Undo preserves the independent sentinel edit', lambda d: closed(d, source))
            if path.read_text(encoding='utf-8') != REFACTOR_SOURCE:
                raise AssertionError('TeX refactoring bypassed disabled autosave')

        try:
            fragment = 'B^s_{p,q}'
            start = REFACTOR_WORKING.index(fragment)
            for keyboard in (False, True):
                self.refactor_cursor(REFACTOR_WORKING, start, start + len(fragment))
                self.key(Key.PERIOD)
                button = 'tex_quick_fix.tex_refactor.extract'
                self.wait_target(button)
                if keyboard:
                    self.key(Key.DIGIT_3, 'none')
                else:
                    self.click(button)
                self.wait('Quick Fix keeps the selected expression in an editable definition',
                          lambda d: current(d) and refactor_draft(d, r'\newcommand{\newmacro}{B^s_{p,q}}'))
                self.wait_target('tex_refactor.definition', focused=True)
                self.native('text', r'\besov' if keyboard else 'besov')
                self.wait('Typing replaces only the suggested command name',
                          lambda d: refactor_draft(d, r'\newcommand{\besov}{B^s_{p,q}}'))
                if keyboard:
                    protected = r'\newcommand{\besov}[3]{B^{#1}_{#2,#3}}'
                    expected = (REFACTOR_WORKING
                                .replace('B^s_{p,q}', r'\besov{s}{p}{q}')
                                .replace('B^s_{p,1}', r'\besov{s}{p}{1}')
                                .replace('B^t_{q,1}', r'\besov{t}{q}{1}')
                                .replace(r'\begin{document}', protected + '%\n\\begin{document}', 1))
                    self.key(Key.A)
                    self.paste_source(protected, check=lambda: self.wait(
                        'Protected script and tuple parameters', lambda d: refactor_draft(d, protected)))
                    self.key(Key.RETURN, 'none')
                    expect_review(owner, REFACTOR_WORKING, expected, 3)
                    accept_and_undo(expected, keyboard=True)
                    continue
                else:
                    self.click('tex_refactor.preview')
                self.wait_refactor_controls(accepted=True)
                self.key(Key.ESCAPE, 'none')
                self.wait('Cancel Quick Fix extraction preserves the source', closed)

            caret = REFACTOR_WORKING.index(r'\sq{ab}') + 2
            admitted = review('inline', REFACTOR_INLINE, caret, 1)
            # The sentinel is a real prior edit. Cmd+Z in the review must not
            # undo it or close the source tab behind the child window.
            self.key(Key.Z)
            self.stable_state(lambda d:
                              refactor_review(d, admitted, REFACTOR_WORKING, REFACTOR_INLINE, 1))
            if getattr(self, 'capture_review', False):
                self.capture_viewport('tex-refactor')
            self.key(Key.ESCAPE, 'none')
            self.wait('Escape cancels and preserves source, revision and tab ownership', lambda d:
                      closed(d) and d['revision'] == admitted['revision']
                      and d['dirty'] is admitted['dirty'])

            review('inline', REFACTOR_INLINE, caret, 1)
            self.key(Key.W)
            self.wait('The close shortcut leaves the original TeX tab open', closed)

            review('inline', REFACTOR_INLINE, caret, 1)
            accept_and_undo(REFACTOR_INLINE, keyboard=True)
            review('inline_all', REFACTOR_ALL, caret, 2)
            accept_and_undo(REFACTOR_ALL)

            self.wait('Project index is ready for label generation',
                      lambda d: d.get('project_index', {}).get('pending') is False)
            prose_caret = REFACTOR_WORKING.index('Ordinary prose') + 1
            self.refactor_action_absent('add_label', REFACTOR_WORKING, prose_caret)
            section_caret = REFACTOR_WORKING.index('Native labels') + 1
            review('add_label', REFACTOR_LABEL, section_caret, 1)
            accept_and_undo(REFACTOR_LABEL)

            boundary_caret = REFACTOR_WORKING.index(r'\term x_i') + 2
            review('inline', REFACTOR_BOUNDARY, boundary_caret, 1)
            accept_and_undo(REFACTOR_BOUNDARY)

            protected_caret = REFACTOR_WORKING.index(r'\sq{raw}') + 2
            self.refactor_action_absent('inline', REFACTOR_WORKING, protected_caret)

            start = REFACTOR_WORKING.index(REFACTOR_FRAGMENT)
            admitted = self.refactor_menu('extract', REFACTOR_WORKING, start, start + len(REFACTOR_FRAGMENT))
            self.wait('Extract opens an editable definition before changing source', lambda d:
                      current(d) and refactor_draft(d, REFACTOR_DEFAULT_DEFINITION)
                      and d['revision'] == admitted['revision'])
            self.wait_target('tex_refactor.definition', focused=True)
            self.key(Key.A)
            self.paste_source(REFACTOR_NAMED_DEFINITION, check=lambda: self.wait(
                'Select All and Paste replace the complete command definition', lambda d:
                refactor_draft(d, REFACTOR_NAMED_DEFINITION) and d['revision'] == admitted['revision']))
            for definition, position, expected in (
                    (REFACTOR_NAMED_DEFINITION, REFACTOR_NAMED_DEFINITION.index('^s') + 1,
                     REFACTOR_ONE_ARGUMENT),
                    (REFACTOR_ONE_ARGUMENT, REFACTOR_ONE_ARGUMENT.index('_{p') + 2,
                     REFACTOR_DEFINITION)):
                self.wait_target('tex_refactor.definition', focused=True)
                self.key(Key.RIGHT)
                self.native('key-burst', 123, 'none', len(definition) - position - 1, 40)
                self.key(Key.LEFT, 'shift')
                self.wait_target('tex_refactor.argument')
                self.click('tex_refactor.argument')
                self.wait('Make argument updates the definition and argument count', lambda d:
                          refactor_draft(d, expected) and d['revision'] == admitted['revision'])
            self.click('tex_refactor.preview')
            self.wait('Extraction reviews the definition and both script-safe uses', lambda d:
                      refactor_review(d, admitted, REFACTOR_WORKING, REFACTOR_EXTRACTED, 2))
            self.wait_refactor_controls(accepted=True)
            if getattr(self, 'capture_review', False):
                self.capture_viewport('tex-refactor')
            accept_and_undo(REFACTOR_EXTRACTED)

            self.click('editor.source')
            self.key(Key.A)
            self.paste_source(REFACTOR_THEOREM)
            self.wait('Project index is ready for theorem label generation',
                      lambda d: d.get('project_index', {}).get('pending') is False)
            theorem_caret = REFACTOR_THEOREM.index('The result has no label') + 1
            review('add_label', REFACTOR_THEOREM_LABEL, theorem_caret, 1, REFACTOR_THEOREM)
            accept_and_undo(REFACTOR_THEOREM_LABEL, REFACTOR_THEOREM)

            self.wait('Project index is ready after undoing the theorem label',
                      lambda d: d.get('project_index', {}).get('pending') is False)
            self.refactor_cursor(REFACTOR_THEOREM, theorem_caret)
            admitted = self.snapshot()['document']
            self.palette_open()
            self.palette_query('label')
            target = 'palette.command.tex_refactor.add_label'
            self.wait_target(target)
            self.click(target)
            expect_review(admitted, REFACTOR_THEOREM, REFACTOR_THEOREM_LABEL, 1)
            self.click('tex_refactor.cancel')
            self.wait('Cancel from the palette leaves the theorem and caret unchanged', lambda d:
                      closed(d, REFACTOR_THEOREM) and d['editor_keyboard_focused']
                      and d['cursor'] == [theorem_caret, theorem_caret])

            self.key(Key.PERIOD)
            target = 'tex_quick_fix.tex_refactor.add_label'
            self.wait_target(target)
            self.key(Key.DIGIT_5, 'none')  # 5 chooses Add label at cursor.
            expect_review(admitted, REFACTOR_THEOREM, REFACTOR_THEOREM_LABEL, 1)
            self.click('tex_refactor.cancel')
            self.wait('Cancel from Quick Fix leaves the theorem unchanged', lambda d:
                      closed(d, REFACTOR_THEOREM) and d['editor_keyboard_focused'])

            self.refactor_action_absent('add_labels', REFACTOR_THEOREM, theorem_caret)
            admitted = self.snapshot()['document']
            self.focus_document_window()
            self.key(Key.F1, 'cmd+alt')  # The app's File-menu shortcut.
            self.wait_target('menu.Add missing labels in this file…')
            self.click('menu.Add missing labels in this file…')
            both_labels = REFACTOR_THEOREM_LABEL.replace(
                r'\section{Native labels}', r'\section{Native labels}\label{sec:1}', 1)
            expect_review(admitted, REFACTOR_THEOREM, both_labels, 2)
            self.click('tex_refactor.cancel')
            self.wait('Cancel from File leaves both prospective labels unapplied', lambda d:
                      closed(d, REFACTOR_THEOREM) and d['editor_keyboard_focused'])
            self.key(Key.Z)
            self.wait('The theorem test edit is independently undoable', closed)
            self.record('tex_refactor', inline_parameter=True, script_attachment_preserved=True,
                        control_word_boundary_preserved=True, all_uses_atomic=True,
                        comment_and_literal_preserved=True, unsafe_literal_action_absent=True,
                        extraction_name_and_review=True, cancel_revision_unchanged=True,
                        generated_section_label_atomic=True, generated_theorem_label_atomic=True,
                        prose_label_action_absent=True, palette_and_quick_fix_label_review=True,
                        file_menu_label_review=True, quick_fix_numbered_label_action=True,
                        modal_undo_and_close_owned=True, one_step_undo_redo=True,
                        source_owner_preserved=True, disk_unchanged=True)
        finally:
            original_failure = sys.exc_info()[1]
            try:
                if refactor_state(self.snapshot()['document'])['visible']:
                    # Cleanup remains possible when the original failure is
                    # an unreachable button. The journey above still requires
                    # its actual Cancel click to work before it can pass.
                    self.key(Key.ESCAPE, 'none')
                    try:
                        self.wait('Escape cleanup closes only the refactor review', lambda d:
                                  refactor_state(d)['phase'] == 'closed')
                    except AssertionError:
                        self.key(Key.W)
                        self.wait('Close shortcut cleans up only the refactor review', lambda d:
                                  refactor_state(d)['phase'] == 'closed')
                self.close_scratch(before['tabs'])
                if auto_save:
                    self.tex_settings([('"auto_save": false', '"auto_save": true')])
            except Exception as cleanup_error:
                if original_failure is None:
                    raise
                self.record('tex_refactor.cleanup.failed', error=str(cleanup_error),
                            original_error=str(original_failure))
