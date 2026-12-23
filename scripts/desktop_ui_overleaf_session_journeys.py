"""Durable Overleaf workspaces through native controls and loopback HTTP only."""
from pathlib import Path
import re

from desktop_ui_overleaf_journeys import (
    overleaf_browser_at, overleaf_reconcile_state, overleaf_review_pair,
    overleaf_review_docked, overleaf_state, workspace_creation_state,
    workspace_creation_options_hidden,
)
from desktop_ui_workspace_switch_journeys import workspace_root_is, workspace_tab_ids

OVERLEAF_SESSION_JOURNEYS = ('overleaf_session', 'overleaf_local_files', 'overleaf_link')
SESSION_SEED = 'Opening baseline.\nMiddle baseline.\nClosing baseline.\n'


def _fingerprint(value):
    from desktop_ui_journeys import fingerprint
    return fingerprint(value)


def overleaf_session_state(document):
    """Missing persistence evidence is never treated as a completed checkpoint."""
    state = overleaf_reconcile_state(document)
    flags = ('offline_mode', 'restored_session', 'session_saved', 'local_save_pending')
    if (any(type(state.get(field)) is not bool for field in flags)
            or 'profile_fingerprint' not in state
            or state['profile_fingerprint'] is not None and
               (not isinstance(state['profile_fingerprint'], str)
                or re.fullmatch(r'[0-9a-f]{16}', state['profile_fingerprint']) is None)
            or state['connection'] and state['profile_fingerprint'] is None
            or state['local_save_pending'] and state['session_saved']
            or state['offline_mode'] and state.get('online') is not False):
        raise AssertionError('Overleaf workspace persistence inspection is missing or malformed')
    return state


def overleaf_offline_saved(document, *, root, source, profile, restored=False):
    state = overleaf_session_state(document)
    return (workspace_root_is(document, root) and document.get('path') == str(root / 'main.txt')
            and document.get('source_fingerprint') == _fingerprint(source)
            and document.get('source_bytes') == len(source.encode('utf-8'))
            and document.get('dirty') is False and not document.get('modal_open')
            and state['connection'] and state['offline_mode'] and not state['source_locked']
            and state['profile_fingerprint'] == profile and state['session_saved']
            and not state['local_save_pending'] and not state['pending']
            and (not restored or state['restored_session']))


class OverleafSessionJourneys:
    def overleaf_session_create_workspace(self, name):
        """Create a real storage base using the same small workspace form as users."""
        root = self.directory.resolve()
        base = root / name
        self.focus_document_window()
        self.key(31, 'cmd+shift')
        self.wait('Local folders opens before creating the Overleaf workspace',
                  lambda d: d['workspace_chooser_visible'])
        self.click('chooser.new_workspace')
        self.wait('The real workspace form opens',
                  lambda d: workspace_creation_state(d)['visible'])
        for target, value, field in (
                ('workspace.parent', str(root), 'parent_fingerprint'),
                ('workspace.name', name, 'name_fingerprint')):
            self.click(target)
            self.wait_target(target, focused=True)
            self.key(0)
            self.native('text', value)
            self.wait('Workspace creation receives exact native input', lambda d:
                      workspace_creation_state(d)[field] == _fingerprint(value))
        if not workspace_creation_state(self.snapshot()['document'])['use_overleaf']:
            self.click('workspace.overleaf')
        self.wait('Overleaf project selection stays in the usual connection window', lambda d:
                  workspace_creation_options_hidden(self.snapshot()))
        self.click('workspace.create')
        self.wait('Created workspace becomes the pending offline storage location', lambda d:
                  not workspace_creation_state(d)['visible']
                  and not workspace_creation_state(d)['busy']
                  and overleaf_state(d)['visible']
                  and overleaf_state(d)['storage_keep_local_copy']
                  and overleaf_state(d)['storage_directory_fingerprint'] == _fingerprint(str(base)))
        if not base.is_dir():
            raise AssertionError('Workspace creation did not create its real folder')
        return base

    def overleaf_paste_signin(self, fixture, signin_count):
        self.wait('This workspace requires its own real HTTP sign-in', lambda d:
                  overleaf_browser_at(d, fixture.login_url)
                  and not overleaf_state(d)['sync_ready'], timeout=15)
        self.overleaf_fixture_button(80)
        self.wait('The HTML password field owns native input', lambda d:
                  (overleaf_state(d).get('browser_keyboard') or {}).get('browser_first_responder'))
        def submit():
            self.overleaf_fixture_button(34)
            self.wait('Cmd+V filled the password field exactly once', lambda d:
                      fixture.auth_observation()['signins'] == signin_count, timeout=5)
        self.paste_source('fixture-v-829', check=submit)

    def overleaf_session_connect(self, fixture, *, signin_count=None, conflict=False):
        self.open_overleaf_connection()
        self.click('overleaf.url')
        self.wait_target('overleaf.url', focused=True)
        self.key(0)
        self.native('text', fixture.url)
        self.wait('The real project address is entered', lambda d:
                  overleaf_state(d)['query_fingerprint'] == _fingerprint(fixture.url))
        self.click('overleaf.connect')
        if signin_count is not None:
            self.overleaf_paste_signin(fixture, signin_count)
        ready = self.wait('Authenticated project reaches a durable fresh working copy', lambda d:
                          overleaf_session_state(d)['sync_ready']
                          and overleaf_session_state(d)['session_saved']
                          and (overleaf_state(d)['source_locked'] is conflict)
                          and overleaf_state(d)['blocked_count'] == (1 if conflict else 0)
                          and not overleaf_session_state(d)['offline_mode'], timeout=25)['document']
        if signin_count is not None and fixture.auth_observation()['signins'] != signin_count:
            raise AssertionError('Workspace login did not use exactly one real fixture form submission')
        return ready

    def overleaf_session_offline_save(self, fixture, root, source, profile):
        self.open_overleaf_connection()
        self.click('overleaf.disconnect')
        self.wait('An explicit disconnect keeps local editing available', lambda d:
                  overleaf_session_state(d)['offline_mode']
                  and not overleaf_state(d)['source_locked'])
        if overleaf_state(self.snapshot()['document'])['visible']:
            self.click('overleaf.hide')
            self.wait('Offline editing returns to the native source window', lambda d:
                      not overleaf_state(d)['visible'])
        server, writes = fixture.source, fixture.save_count
        self.overleaf_replace_source(source)
        self.key(1)
        self.wait('Offline Save writes source and the restart checkpoint without publishing', lambda d:
                  overleaf_offline_saved(d, root=root, source=source, profile=profile)
                  and (root / 'main.txt').read_text(encoding='utf-8') == source, timeout=20)
        if fixture.source != server or fixture.save_count != writes:
            raise AssertionError('Offline Save sent a document to the remote server')

    def overleaf_session_reopen(self, base, root, source, profile, *, conflict=False):
        old = workspace_tab_ids(self.snapshot()['document'])
        local = self.directory.resolve()
        self.choose_workspace(local)
        self.wait('Switching workspace retires every old project-owned page', lambda d:
                  workspace_root_is(d, local) and not set(workspace_tab_ids(d)).intersection(old)
                  and not d['modal_open'], timeout=20)
        local_tabs = workspace_tab_ids(self.snapshot()['document'])
        self.choose_workspace(base)
        return self.wait('Reopening the selected storage base reconnects its own remembered login', lambda d:
                         workspace_root_is(d, root)
                         and d.get('source_fingerprint') == _fingerprint(source)
                         and overleaf_session_state(d)['profile_fingerprint'] == profile
                         and overleaf_session_state(d)['session_saved']
                         and overleaf_state(d)['sync_ready']
                         and overleaf_state(d)['source_locked'] is conflict
                         and not overleaf_session_state(d)['offline_mode']
                         and not set(workspace_tab_ids(d)).intersection(local_tabs), timeout=25)['document']

    def overleaf_session(self):
        """Roundtrip durable local drafts, three-way reviews, and scoped login stores."""
        from overleaf_auth_fixture import AuthStorageFixture
        initial = self.snapshot()['document']
        initial_auto_save = initial.get('auto_save')
        if type(initial_auto_save) is not bool:
            raise AssertionError('Autosave observation is unavailable')
        if initial_auto_save:
            self.tex_settings([('"auto_save": true', '"auto_save": false')])
        with AuthStorageFixture(connection_events=True, multi_sessions=True, test_paste=True) as fixture:
            fixture.replace_remote(SESSION_SEED)
            fixture.release_assets.set()
            fixture.enable_auth()
            first_base = self.overleaf_session_create_workspace('overleaf-workspace-a')
            first = self.overleaf_session_connect(fixture, signin_count=1)
            first_root = Path(first['path']).parent
            first_profile = overleaf_session_state(first)['profile_fingerprint']
            if first_root != first_base:
                raise AssertionError('Created workspace was not retained as the selected storage base')
            if not fixture.connection_requested.wait(2):
                raise AssertionError('The fixture never started its connection watch')
            fixture.lose_connection()
            self.wait('Transport loss leaves the native source editable', lambda d:
                      overleaf_session_state(d)['offline_mode'] and not overleaf_state(d)['source_locked'])
            dropped = SESSION_SEED.replace('Opening baseline.', 'Saved during a drop.')
            self.overleaf_replace_source(dropped)
            writes = fixture.save_count
            self.key(1)
            self.wait('Save reaches disk while the server is unavailable', lambda d:
                      overleaf_offline_saved(d, root=first_root, source=dropped, profile=first_profile)
                      and (first_root / 'main.txt').read_text(encoding='utf-8') == dropped)
            self.wait('Reconnect and publication need no manual click', lambda d:
                      overleaf_state(d)['sync_ready'] and overleaf_session_state(d)['session_saved']
                      and fixture.source == dropped and fixture.save_count == writes + 1, timeout=35)
            local = SESSION_SEED.replace('Opening baseline.', 'Opening local edit.')
            self.overleaf_session_offline_save(fixture, first_root, local, first_profile)
            remote = dropped.replace('Closing baseline.', 'Closing remote edit.')
            merged = local.replace('Closing baseline.', 'Closing remote edit.')
            fixture.replace_remote(remote)
            writes = fixture.save_count
            self.overleaf_session_reopen(first_base, first_root, merged, first_profile)
            self.wait('Reconnect merges and syncs a previously saved offline draft', lambda d:
                      d['source_fingerprint'] == _fingerprint(merged) and not d['dirty']
                      and overleaf_reconcile_state(d)['blocked_count'] == 0
                      and fixture.save_count == writes + 1
                      and overleaf_session_state(d)['session_saved'])
            if fixture.source != merged or fixture.save_count != writes + 1:
                raise AssertionError('Reconnect did not publish exactly one conflict-free saved draft')
            self.record('overleaf.session_offline_merge', workspace_association_restored=True,
                        local_save_survived_workspace_switch=True, fresh_remote_merge=True,
                        automatic_server_save=True, remote_account=False)

            overlapping_local = merged.replace('Middle baseline.', 'Middle local edit.')
            overlapping_remote = merged.replace('Middle baseline.', 'Middle remote edit.')
            self.overleaf_session_offline_save(fixture, first_root, overlapping_local, first_profile)
            fixture.replace_remote(overlapping_remote)
            writes = fixture.save_count
            self.overleaf_session_reopen(first_base, first_root, overlapping_local, first_profile, conflict=True)
            self.wait('Overlapping durable edits require explicit review after reconnect', lambda d:
                      d['source_fingerprint'] == _fingerprint(overlapping_local)
                      and overleaf_reconcile_state(d)['blocked_count'] == 1
                      and overleaf_state(d)['source_locked'])
            for cancel in (True, False):
                self.open_overleaf_connection()
                self.click('overleaf.review')
                self.wait('The diff presents the complete refreshed remote and saved local versions', lambda d:
                          overleaf_review_pair(d, overlapping_remote, overlapping_local))
                overleaf_review_docked(self.snapshot())
                self.click('overleaf.review.cancel' if cancel else 'overleaf.review.use_local')
                self.wait('Review closes while preserving the explicit resolution state', lambda d:
                          not overleaf_reconcile_state(d)['review']['open']
                          and overleaf_state(d)['blocked_count'] == (1 if cancel else 0)
                          and d['source_fingerprint'] == _fingerprint(overlapping_local))
                if fixture.source != overlapping_remote or fixture.save_count != writes:
                    raise AssertionError('Review cancellation or local choice silently published source')
            self.overleaf_save_fixture(fixture, overlapping_local)
            self.wait('The resolved session checkpoint is durable', lambda d:
                      overleaf_session_state(d)['session_saved'])
            self.record('overleaf.session_conflict', exact_diff_pair=True, cancel_retains_conflict=True,
                        explicit_resolution=True, explicit_server_save=True, remote_account=False)

            # Same origin and project, different workspace: browser cookies must
            # be distinct, and signing in here must leave the first session valid.
            self.choose_workspace(self.directory.resolve())
            self.wait('A plain workspace leaves the completed project', lambda d:
                      workspace_root_is(d, self.directory.resolve()) and not d['modal_open'])
            second_base = self.overleaf_session_create_workspace('overleaf-workspace-b')
            second = self.overleaf_session_connect(fixture, signin_count=2)
            second_profile = overleaf_session_state(second)['profile_fingerprint']
            if first_profile == second_profile or Path(second['path']).parent != second_base:
                raise AssertionError('Distinct workspaces shared a browser profile or local storage root')
            counts = fixture.session_project_counts()
            if set(counts) != {1, 2}:
                raise AssertionError('The real WebViews never used two distinct synthetic authenticated sessions')
            self.overleaf_session_reopen(first_base, first_root, overlapping_local, first_profile)
            after = fixture.session_project_counts()
            if (fixture.auth_observation()['signins'] != 2 or after.get(1, 0) <= counts[1]
                    or after.get(2) != counts[2]):
                raise AssertionError('Reopening the first workspace lost or borrowed another workspace login')
            self.record('overleaf.session_profile_isolation', separate_profile_ids=True,
                        two_real_http_signins=True, original_login_reused=True,
                        cookie_material_observed=False, remote_account=False)
            # Leave only fixture-owned local files active and return preferences.
            self.choose_workspace(self.directory.resolve())
            self.wait('The completed session journey returns to its original local workspace', lambda d:
                      workspace_root_is(d, self.directory.resolve()) and not d['modal_open'])
            if initial_auto_save:
                self.tex_settings([('"auto_save": false', '"auto_save": true')])
