"""Native TeX conversion and opt-in autofixes; observation never dispatches edits."""

from desktop_ui_keys import Key

AUTOFIX_JOURNEYS = ('tex_autofix', 'tex_math_conversion')

AUTOFIX_SOURCE = (
    # Keep this fixture focused on the TeX rules and save triggers.
    '% !TeX spellcheck = none\n'
    'α Figure \t\n  \\ref{fig:a}, equation  \\eqref{eq:a}.\n'
    '% diag: off\nProtected \\ref{protected}.\n% diag: on\n'
    '\\begin{verbatim}\nLiteral \\ref{literal}.\n\\end{verbatim}\n'
)
AUTOFIX_EXPECTED = AUTOFIX_SOURCE.replace('Figure \t\n  \\ref', 'Figure~\\ref').replace('equation  \\eqref', 'equation~\\eqref')
AUTOFIX_SAVE_FIELDS = {'manual': 'autofix_on_manual_save', 'auto': 'autofix_on_autosave'}
AUTOFIX_OWNER_FIELDS = ('path', 'document_kind', 'tabs', 'active_tab_id',
                        'preview_tab_id', 'preview_path', 'workspace_root_fingerprint')


def autofix_saved(document, owner, source, trigger, enabled):
    """A saved fix needs its exact source owner and completed save pipeline."""
    from desktop_ui_journeys import fingerprint
    if trigger not in AUTOFIX_SAVE_FIELDS:
        raise AssertionError('Unknown autofix save trigger')
    for field in AUTOFIX_SAVE_FIELDS.values():
        if type(document.get(field)) is not bool:
            raise AssertionError('Effective autofix save-trigger inspection is unavailable: ' + field)
    state = document.get('autofix')
    if not isinstance(state, dict) or state.get('phase') not in ('idle', 'running', 'cancelling', 'failed'):
        raise AssertionError('Autofix lifecycle inspection is unavailable')
    if state['phase'] == 'failed':
        raise AssertionError('TeX autofixing failed before saving')
    for field in (*AUTOFIX_OWNER_FIELDS, 'save_operation', 'formatting_phase', 'dirty'):
        if field not in document or (field in AUTOFIX_OWNER_FIELDS and field not in owner):
            raise AssertionError('Save inspection is missing ' + field)
    return (all(type(document[field]) is type(owner[field]) and document[field] == owner[field]
                for field in AUTOFIX_OWNER_FIELDS)
            and document[AUTOFIX_SAVE_FIELDS[trigger]] is enabled
            and document.get('source_fingerprint') == fingerprint(source)
            and document.get('source_bytes') == len(source.encode('utf-8'))
            and document['dirty'] is False and document.get('modal_open') is False
            and state['phase'] == 'idle' and document['save_operation'] is None
            and document['formatting_phase'] == 'idle')


class AutofixJourneys:
    def autofix_fixture(self, name, source):
        before = self.snapshot()['document']
        path = self.directory / name
        if path.exists():
            raise AssertionError('Autofix fixture must have its own new path')
        path.write_text(source, encoding='utf-8')
        self.open_native_file(path)
        self.source_is(source)
        return path, before

    def tex_autofix(self):
        from desktop_ui_journeys import fingerprint
        before = self.snapshot()['document']
        auto_save = before['auto_save']
        original_rules = before['autofix_rules']
        original_enabled = 'reference-ties' in original_rules['enabled']
        original_save = {trigger: before.get(field) for trigger, field in AUTOFIX_SAVE_FIELDS.items()}
        if any(type(value) is not bool for value in original_save.values()):
            raise AssertionError('Effective autofix save-trigger preferences are unavailable')
        original_formatter = before['tex_formatter']
        if original_formatter not in ('badness', 'tex-fmt', 'disabled'):
            raise AssertionError('Effective TeX formatter inspection is unavailable')
        formatter_changed = False

        def reference_enabled(enabled):
            current = 'reference-ties' in self.snapshot()['document']['autofix_rules']['enabled']
            if current == enabled:
                return
            self.settings()
            self.setting_section('eqref', 'TeX autofixing')
            self.wait_target('settings.autofix.reference-ties')
            self.click('settings.autofix.reference-ties')
            self.wait('Reference autofix checkbox changes the applied preference', lambda d:
                      ('reference-ties' in d['autofix_rules']['enabled']) is enabled)
            self.close_settings()
            self.click('editor.source')

        def on_save_enabled(trigger, enabled):
            field = AUTOFIX_SAVE_FIELDS[trigger]
            if self.snapshot()['document'][field] is enabled:
                return
            other = {key: self.snapshot()['document'][key]
                     for key in AUTOFIX_SAVE_FIELDS.values() if key != field}
            label = 'Autofix on manual save' if trigger == 'manual' else 'Autofix on autosave'
            target = 'settings.autofix.on_manual_save' if trigger == 'manual' else 'settings.autofix.on_autosave'
            self.settings()
            self.setting_section(label.lower(), 'TeX autofixing')
            self.wait_target(target)
            self.click(target)
            self.wait(label + ' checkbox changes only its applied preference', lambda d:
                      d[field] is enabled and all(d[key] is value for key, value in other.items()))
            self.close_settings()
            self.click('editor.source')

        def global_autosave(enabled):
            current = self.snapshot()['document']['auto_save']
            if current is not enabled:
                self.tex_settings([('"auto_save": ' + str(current).lower(),
                                    '"auto_save": ' + str(enabled).lower())])

        if auto_save:
            self.tex_settings([('"auto_save": true', '"auto_save": false')])
        path, owner = self.autofix_fixture('autofix-native.tex', AUTOFIX_SOURCE)
        try:
            on_save_enabled('manual', False)
            on_save_enabled('auto', True)
            reference_enabled(False)
            self.key(Key.PERIOD)  # Cmd+. opens the TeX quick-fix panel.
            self.wait('TeX Quick Fix is visible', lambda d: d['tex_quick_fix_visible'])
            checked = self.wait('Quick Fix finishes checking enabled rules', lambda d:
                      d['tex_quick_fix_visible'] and not d['tex_quick_fix_checking'])
            if 'reference-ties' in checked['document']['tex_quick_fix_rules']:
                raise AssertionError('Quick Fix offered a disabled reference rule')
            self.key(Key.R, 'none')  # R selects the reference spacing rule.
            self.stable_state(lambda d:
                      d['tex_quick_fix_visible'] and d['autofix']['phase'] == 'idle'
                      and d['source_fingerprint'] == fingerprint(AUTOFIX_SOURCE))
            self.key(Key.ESCAPE, 'none')
            self.wait('Escape closes the quick-fix panel without an edit', lambda d:
                      not d['tex_quick_fix_visible']
                      and d['source_fingerprint'] == fingerprint(AUTOFIX_SOURCE))
            self.key(Key.F, 'cmd+alt+shift')
            self.wait('Disabled reference rule leaves source and issue unchanged', lambda d:
                      d['source_fingerprint'] == fingerprint(AUTOFIX_SOURCE)
                      and d['autofix']['phase'] == 'idle'
                      and d['status_message'].startswith('No enabled TeX autofixes found.'), timeout=35)
            reference_enabled(True)
            self.key(Key.PERIOD)
            self.wait('Enabling a rule exposes it in TeX Quick Fix', lambda d: d['tex_quick_fix_visible'])
            self.wait_target('tex_quick_fix.reference-ties')
            self.key(Key.R, 'none')
            self.wait('One key applies the selected quick-fix and restores the source', lambda d:
                      not d['tex_quick_fix_visible'] and d['autofix']['phase'] == 'idle'
                      and d['source_fingerprint'] == fingerprint(AUTOFIX_EXPECTED)
                      and d['status_message']
                      == 'Applied 2 TeX autofixes · Non-breaking spaces before references', timeout=35)
            self.key(Key.PERIOD)
            checked = self.wait('Quick Fix checks the corrected source', lambda d:
                      d['tex_quick_fix_visible'] and not d['tex_quick_fix_checking'])
            # Hit rectangles can outlive the previous native popup. Check
            # the same ready model that supplied the corrected document.
            if 'reference-ties' in checked['document']['tex_quick_fix_rules']:
                raise AssertionError('Quick Fix offered reference spacing after it was fixed')
            self.key(Key.ESCAPE, 'none')
            self.wait('Closing Quick Fix preserves the corrected source', lambda d:
                      not d['tex_quick_fix_visible'] and d['source_fingerprint'] == fingerprint(AUTOFIX_EXPECTED))
            self.key(Key.Z)
            self.source_is(AUTOFIX_SOURCE)
            self.key(Key.F, 'cmd+alt+shift')
            self.wait('One shortcut fixes every enabled reference spacing issue', lambda d:
                      d['source_fingerprint'] == fingerprint(AUTOFIX_EXPECTED)
                      and d['autofix']['phase'] == 'idle'
                      and d['status_message'].startswith('Applied 2 TeX autofixes'), timeout=35)
            revision = self.snapshot()['document']['revision']
            self.key(Key.F, 'cmd+alt+shift')
            self.wait('Repeated autofix reaches an unchanged idle document', lambda d:
                      d['autofix']['phase'] == 'idle' and d['revision'] == revision
                      and d['status_message'].startswith('No enabled TeX autofixes found.'), timeout=35)
            self.key(Key.Z)
            self.source_is(AUTOFIX_SOURCE)
            self.key(Key.Z, 'cmd+shift')
            self.source_is(AUTOFIX_EXPECTED)
            self.key(Key.Z)
            self.source_is(AUTOFIX_SOURCE)
            if path.read_text(encoding='utf-8') != AUTOFIX_SOURCE:
                raise AssertionError('Autofix bypassed disabled autosave')
            # Manual Save normally also formats. Pin only that independent
            # preference while checking the exact autofix-before-save bytes.
            if original_formatter != 'disabled':
                self.tex_settings([('"formatter": "' + original_formatter + '"',
                                    '"formatter": "disabled"')])
                formatter_changed = True
            save_owner = self.snapshot()['document']
            off_source = AUTOFIX_SOURCE.replace('α Figure', 'β Figure')
            self.click('editor.source')
            self.key(Key.A)
            self.paste_source(off_source)
            self.wait('Native edit is unsaved while manual-save autofix is off', lambda d:
                      d['dirty'] and d['autofix_on_manual_save'] is False
                      and d['autofix_on_autosave'] is True)
            self.key(Key.S)
            self.wait('Saving with autofix off preserves the reference spacing', lambda d:
                      autofix_saved(d, save_owner, off_source, 'manual', False), timeout=35)
            if path.read_text(encoding='utf-8') != off_source:
                raise AssertionError('Disabled manual-save autofix changed or lost the saved source')
            on_save_enabled('manual', True)
            on_save_enabled('auto', False)
            on_source = AUTOFIX_SOURCE.replace('α Figure', 'γ Figure')
            on_expected = AUTOFIX_EXPECTED.replace('α Figure', 'γ Figure')
            self.click('editor.source')
            self.key(Key.A)
            self.paste_source(on_source)
            self.wait('Typing does not trigger the opted-in save fix', lambda d:
                      d['dirty'] and d['autofix_on_manual_save'] is True
                      and d['autofix_on_autosave'] is False
                      and d['source_fingerprint'] == fingerprint(on_source))
            self.key(Key.S)
            self.wait('Save fixes the source before finishing its owned write', lambda d:
                      autofix_saved(d, save_owner, on_expected, 'manual', True), timeout=35)
            if path.read_text(encoding='utf-8') != on_expected:
                raise AssertionError('Autofix on manual save did not write the corrected source')
            global_autosave(True)
            auto_off_source = AUTOFIX_SOURCE.replace('α Figure', 'δ Figure')
            self.click('editor.source')
            self.key(Key.A)
            self.paste_source(auto_off_source)
            self.wait('Autosave with only manual fixes enabled preserves source spacing', lambda d:
                      d['auto_save'] is True and d['autofix_on_manual_save'] is True
                      and autofix_saved(d, save_owner, auto_off_source, 'auto', False), timeout=35)
            if path.read_text(encoding='utf-8') != auto_off_source:
                raise AssertionError('Manual-save preference leaked into autosave')
            on_save_enabled('manual', False)
            on_save_enabled('auto', True)
            auto_on_source = AUTOFIX_SOURCE.replace('α Figure', 'ε Figure')
            auto_on_expected = AUTOFIX_EXPECTED.replace('α Figure', 'ε Figure')
            self.click('editor.source')
            self.key(Key.A)
            self.paste_source(auto_on_source)
            self.wait('Autosave independently corrects its source before completing', lambda d:
                      d['auto_save'] is True and d['autofix_on_manual_save'] is False
                      and autofix_saved(d, save_owner, auto_on_expected, 'auto', True), timeout=35)
            if path.read_text(encoding='utf-8') != auto_on_expected:
                raise AssertionError('Autofix on autosave did not write corrected source')
            global_autosave(False)
            self.record('tex_autofix', native_shortcut=True, settings_toggle=True,
                        quick_fix_single_key=True, quick_fix_disabled_preserved=True,
                        quick_fix_escape_preserved=True,
                        all_enabled_references=True, comment_and_raw_protected=True,
                        one_step_undo_redo=True, idempotent=True, manual_disk_unchanged=True,
                        initial_manual_default_off=not original_save['manual'],
                        initial_autosave_default_off=not original_save['auto'],
                        independent_save_toggles=True, manual_disabled_preserved=True,
                        manual_save_corrected=True, autosave_disabled_preserved=True,
                        autosave_corrected=True, saved_clean_and_idle=True,
                        saved_source_owner_preserved=True)
        finally:
            global_autosave(False)
            for trigger, enabled in original_save.items():
                on_save_enabled(trigger, enabled)
            reference_enabled(original_enabled)
            if formatter_changed:
                self.tex_settings([('"formatter": "disabled"',
                                    '"formatter": "' + original_formatter + '"')])
            self.close_scratch(owner['tabs'])
            if auto_save:
                self.tex_settings([('"auto_save": false', '"auto_save": true')])

    def tex_math_conversion(self):
        from desktop_ui_journeys import fingerprint
        auto_save = self.snapshot()['document']['auto_save']
        if auto_save:
            self.tex_settings([('"auto_save": true', '"auto_save": false')])
        source = 'Before \\((α)\\)  , after.\n'
        path, before = self.autofix_fixture('math-conversion-native.tex', source)
        fixture_owner = self.snapshot()['document']
        owner_fields = ('path', 'tabs', 'active_tab_id', 'preview_tab_id', 'preview_path', 'document_kind')

        def owns_source(document):
            return all(document[field] == fixture_owner[field] for field in owner_fields)

        def source_is_owned(expected, message, *, timestamp_suffix=False):
            self.wait('Exact math source and original document owner', lambda d:
                      owns_source(d) and d['source_fingerprint'] == fingerprint(expected)
                      and d['source_bytes'] == len(expected.encode('utf-8'))
                      and ((d['status_message'] or '').startswith(message) if timestamp_suffix
                           else d['status_message'] == message))

        try:
            with self.exact_math_conversion():
                def menu_choice(label, *, quick_fix=False):
                    self.click('editor.source')
                    self.wait('TeX source owns the keyboard after Settings', lambda d:
                              owns_source(d) and d['editor_keyboard_focused'])
                    self.key(Key.UP, 'cmd')
                    # Scalar 10 is inside either form, before the Unicode alpha.
                    for _ in range(10):
                        self.key(Key.RIGHT, 'none')
                    self.wait('Caret enters the selected formula', lambda d:
                              owns_source(d) and d['editor_keyboard_focused']
                              and d['cursor'] == [10, 10])
                    if quick_fix:
                        self.key(Key.PERIOD)
                        self.wait_target('tex_quick_fix.convert_math')
                        if self.capture_review:
                            self.capture_viewport('popup')
                        self.key(Key.DIGIT_0, 'none')  # 0 opens the conversion submenu.
                        self.wait_target('tex_quick_fix.math.1')
                        if self.capture_review:
                            self.capture_viewport('popup')
                        self.key(Key.DIGIT_1, 'none')  # 1 selects the other math form.
                        return
                    self.wait_target('editor.caret')
                    caret = self.snapshot()['targets']['editor.caret']
                    self.right_click_at(caret['x'], caret['y'])
                    self.wait_target('menu.Convert to…')
                    row = self.snapshot()['targets']['menu.Convert to…']
                    self.native('move', row['x'], row['y'])
                    self.wait_target('menu.' + label)
                    self.click('menu.' + label)
                menu_choice(r'Display math \[...\]')
                display = 'Before \\[(α),\\] after.\n'
                source_is_owned(display, 'Converted to display math and moved punctuation inside')
                menu_choice(r'Inline math \(...\)', quick_fix=True)
                source_is_owned('Before \\((α)\\), after.\n', 'Converted to inline math')
                self.key(Key.Z)
                source_is_owned(display, 'Undid to ', timestamp_suffix=True)
                self.key(Key.Z)
                source_is_owned(source, 'Undid to ', timestamp_suffix=True)
                self.click('editor.source')
                self.key(Key.UP, 'cmd')
                for _ in range(10):
                    self.key(Key.RIGHT, 'none')
                self.wait('Caret enters the inner parentheses', lambda d:
                          owns_source(d) and d['cursor'] == [10, 10])
                self.key(Key.PERIOD)
                self.wait_target('tex_quick_fix.tex_refactor.brackets')
                self.key(Key.G, 'none')
                self.wait_target('tex_quick_fix.brackets.2')
                self.key(Key.DIGIT_2, 'none')  # 2 selects automatic sizing
                source_is_owned(source.replace('(α)', r'\left(α\right)'), r'Converted brackets to \left … \right')
                self.key(Key.Z)
                source_is_owned(source, 'Undid to ', timestamp_suffix=True)
                if path.read_text(encoding='utf-8') != source:
                    raise AssertionError('Math conversion bypassed disabled autosave')
                self.record('tex_math_conversion', dynamic_inline_display=True,
                            quick_fix_numbered_submenu=True,
                            spaced_punctuation_moves_with_mode=True, one_step_undo=True,
                            source_owner_preserved=True, disk_unchanged=True)
        finally:
            self.close_scratch(before['tabs'])
            if auto_save:
                self.tex_settings([('"auto_save": false', '"auto_save": true')])
