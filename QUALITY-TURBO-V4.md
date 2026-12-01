# Quality Turbo V4 — print document safety

Based on V3. Preview keys now include document identity and edit generation. A dialog is bound to the document that opened it; switching documents cancels the stale dialog on the next pass, and submission is refused if the identity changed. Printer settings and all V3 performance changes remain. Includes a regression test for document switching. Not yet compiled or tested on Windows.
