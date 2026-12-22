# Quality Ultra Turbo V45 -- Konica 558e
The physical standalone BAT used Windows.Data.Pdf at 600 DPI with a white opaque
24-bit RGB bitmap and System.Drawing.Printing.PrintDocument.
V45 uses one embedded file-based engine for all 558e jobs, retaining the BAT's
A4 fit and exact DrawImage operation. Multi-page, copy count and duplex settings
extend the same engine; driver-native paper selection is retained. An original,
unmodified PDF is passed without recomposition whenever its layout allows.
Edited and imposed pages are composed to preserve their content and the same
native renderer still handles the result. Do not bypass document permissions.
Legitimate blank pages are retained; ink and GDI geometry are logged.
A per-version process socket prevents an old version accepting V45 file opens.
The tests include native rendering and actual virtual spool output when available.
These checks do not substitute for the physical Konica test. No driver or global
queue settings are changed. Open the new PdfCraft-Turbo.exe from the extracted ZIP.
