"""Native PDF layout and print checks."""
import hashlib
from pathlib import Path

ASSET_LAYOUT_JOURNEYS = ('pdf_layout', 'print_pdf')


def pdf_fixture():
    content = b'BT /F1 20 Tf 30 130 Td (Opened PDF layout fixture) Tj ET\n'
    objects = [b'<< /Type /Catalog /Pages 2 0 R >>',
               b'<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
               b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 360 180] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>',
               b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
               b'<< /Length ' + str(len(content)).encode() + b' >>\nstream\n' + content + b'endstream']
    result = bytearray(b'%PDF-1.4\n')
    offsets = []
    for index, obj in enumerate(objects, 1):
        offsets.append(len(result))
        result.extend(str(index).encode() + b' 0 obj\n' + obj + b'\nendobj\n')
    xref = len(result)
    result.extend(b'xref\n0 6\n0000000000 65535 f \n')
    for offset in offsets:
        result.extend(f'{offset:010d} 00000 n \n'.encode())
    result.extend(b'trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n' + str(xref).encode() + b'\n%%EOF\n')
    return bytes(result)


def pdf_layout_settled(document, path, mode, preview_id):
    expected = {'Code': 'Asset', 'Split': 'SplitAsset', 'Preview': 'Preview'}[mode]
    return (document['path'] == str(path) and document['view_mode'] == mode
            and document['workspace_content'] == expected
            and document['preview_surface_visible'] == (mode != 'Code')
            and document['preview_tab_id'] == preview_id
            and document['active_tab_id'] != preview_id
            and (mode == 'Preview' or document['asset_pdfium_ready']))


class AssetLayoutJourneys:
    def print_pdf(self):
        self.focus_document_window()
        state = self.snapshot()['document']
        if state['view_mode'] != 'Split':
            self.key(20)
        if state['preview_requested_backend'] not in ('Interactive', 'InteractivePartial'):
            self.choose_backend('Interactive', save_pdf=False)
        before = self.wait('Tinymist preview is ready to print', lambda d:
                           d['view_mode'] == 'Split' and d['preview_native_ready']
                           and d['preview_backend'] in ('Tinymist', 'Tinymist partial'))['document']
        source = Path(before['path'])
        source_bytes = source.read_bytes()
        destination = source.with_suffix('.pdf')

        def close_print_sheet(owner):
            self.wait_native_button('Print', require_enabled=False)
            self.wait_native_button('Cancel')
            self.wait('Print sheet attaches to the initiating window', lambda d: d[owner] is True)
            self.native('ax-press-title', 'Cancel')  # Never print or change printer settings.
            self.wait('Cancel dismisses the native print sheet', lambda d: d[owner] is False)

        # The active renderer is Tinymist. Printing must privately generate
        # a PDF while leaving both the source and adjacent output untouched.
        self.palette_open()
        palette = self.palette_query('Print PDF')
        if palette['palette_selected'] is None or palette['palette_selected'] not in palette['palette_enabled']:
            raise AssertionError('Print PDF is unavailable in the command palette')
        self.key(36, 'none')
        close_print_sheet('native_document_sheet')
        self.wait('Print reports the source PDF without a disk export', lambda d:
                  d['status_message'] == 'Opened print dialog for ' + source.stem
                  and d['active_tab_id'] == before['active_tab_id']
                  and d['preview_tab_id'] == before['preview_tab_id']
                  and d['pdf_output_state'] == 'Unverified'
                  and not d['pdf_output_pending'])
        if destination.exists() or source.read_bytes() != source_bytes:
            raise AssertionError('Printing modified the source or wrote an adjacent PDF')

        path = self.directory / 'print-opened.pdf'
        encoded = pdf_fixture()
        path.write_bytes(encoded)
        self.open_native_file(path, focus_source=False)
        self.key(19)  # Show the asset without the companion source preview.
        self.wait('Opened PDF owns the visible preview', lambda d:
                  d['view_mode'] == 'Code' and d['asset_pdfium_ready'])
        self.click('preview.open')
        self.wait('Preview controls belong to the opened PDF', lambda d:
                  d['preview_controls_target'] == 'asset')
        self.click('preview.Pop out')
        self.wait('Opened PDF is detached', lambda d: d['preview_popout'])
        child_owner = 'tiptoptyp Preview'
        self.native_wait('native PDF preview window exists', lambda windows:
                         any(w.get('AXTitle') == child_owner for w in windows))
        self.native('raise', child_owner)
        self.native_wait('native PDF preview window owns keyboard', lambda windows:
                         any(w.get('AXTitle') == child_owner and w.get('AXFocused') for w in windows))
        self.key(35)  # Cmd+P while the independent PDF window owns focus.
        close_print_sheet('native_preview_sheet')
        self.wait('Print reports the detached open PDF', lambda d:
                  d['path'] == str(path) and d['preview_popout']
                  and d['status_message'] == 'Opened print dialog for ' + path.stem)
        self.native('close', child_owner)
        self.wait('PDF returns to the document', lambda d: not d['preview_popout'])
        if path.read_bytes() != encoded:
            raise AssertionError('Printing modified the opened PDF')

        broken = self.directory / 'print-unreadable.pdf'
        broken.write_bytes(b'Not a valid PDF.')
        self.open_native_file(broken, focus_source=False)
        self.key(35)
        self.wait('A corrupt PDF has an explicit print failure', lambda d:
                  d['path'] == str(broken)
                  and d['status_message'] == 'Could not print. PDFKit could not read the PDF')
        if self.snapshot()['document']['native_document_sheet']:
            raise AssertionError('A corrupt PDF opened a native print sheet')
        self.record('pdf.print.complete', source_preview=True, detached_pdf=True,
                    unreadable_pdf=True, dismissed_print_sheets=2)

    def pdf_layout(self):
        self.focus_document_window()
        self.ensure_typesetting_tab()
        self.key(35, 'cmd+alt')
        self.wait('The source owns the designated preview', lambda d: d['preview_tab_id'] == d['active_tab_id'])
        self.key(20)
        self.choose_backend('InteractivePartial', save_pdf=False)
        before = self.snapshot()['document']
        preview_id = before['preview_tab_id']
        if preview_id != before['active_tab_id']:
            raise AssertionError('PDF layout requires a designated source tab')
        path = self.directory / 'opened-layout.pdf'
        encoded = pdf_fixture()
        path.write_bytes(encoded)
        self.open_native_file(path, focus_source=False)
        self.wait('The real PDF opens beside its designated source preview', lambda d:
                  pdf_layout_settled(d, path, 'Split', preview_id), timeout=30)
        for cycle in range(2):
            for mode in ('Code', 'Preview', 'Split'):
                if cycle == 0 and mode in ('Code', 'Preview'):
                    self.click('preview.open')
                    self.wait('Controls open for the viewer that is about to hide',
                              lambda d: d['preview_controls_visible'] is True)
                self.click('toolbar.layout')
                self.wait_target('layout.' + mode.lower())
                self.click('layout.' + mode.lower())
                settled = lambda d: pdf_layout_settled(d, path, mode, preview_id)
                self.wait('Opened PDF layout becomes ' + mode, settled, timeout=20)
                self.stable_state(settled)
                if cycle == 0 and mode in ('Code', 'Preview'):
                    self.wait('A hidden viewer cannot leave its controls over the visible viewer',
                              lambda d: not d['preview_controls_visible'])
                self.record('pdf.layout', mode=mode, cycle=cycle)
        for key, mode in [(19, 'Code'), (20, 'Split')]:
            self.key(key)
            self.wait('Layout shortcut works with a PDF tab', lambda d:
                      pdf_layout_settled(d, path, mode, preview_id), timeout=20)
        if path.read_bytes() != encoded:
            raise AssertionError('Changing PDF layout rewrote the PDF')
        self.focus_document_window()
        self.key(13)
        self.wait('Closing the PDF restores the original source and preview', lambda d:
                  d['active_tab_id'] == preview_id and d['path'] == before['path']
                  and d['preview_tab_id'] == preview_id
                  and d['source_fingerprint'] == before['source_fingerprint'])
        self.record('pdf.layout.complete', pdf_sha256=hashlib.sha256(encoded).hexdigest())
