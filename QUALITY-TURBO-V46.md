# Quality Ultra Turbo V46 — Konica 558e

Physical regression verified on V45: Form fields only produced a 600 DPI bitmap with zero sampled ink and a blank physical sheet. Selecting Document and markups on the identical PDF used the original file, produced nonzero sampled ink, and printed correctly on the Konica 558e PCL.

V46 resets the 558e to Document and markups each time it opens or switches to that printer. The forms-only option is excluded for this queue; stale settings are normalized also at the engine settings boundary, so preview and printing agree. Other queues retain the forms-only option. Explicit document/stamp modes and composed layouts remain supported; document print permissions are not bypassed.

The physically validated Windows.Data.Pdf + opaque RGB 24-bit + PrintDocument 600 DPI engine remains unchanged. Ordinary unmodified Fit jobs pass the original PDF and selected pages to it. Copies, ordering, duplex and intentional blank pages remain supported. Blank ink sampling is now reported in the completion notice as well as the log; it does not discard legitimate blank sheets. This is diagnostic sampling, not a substitute for a physical print.

Run the new PdfCraft-Turbo.exe after extracting all files. V46 uses a distinct process socket. Hosted CI exercises the regression and native rendering; a physical test of the compiled V46 remains required.
