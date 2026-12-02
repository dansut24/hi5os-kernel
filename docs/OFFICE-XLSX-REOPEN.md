# Build 168 follow-up: XLSX reopen
Manual report: all other tested saving functions worked; opening exported XLSX displayed raw XML/bytes in Hi5Explorer. Preserve the Build 168 green baseline (12d9eb0d8ad4002b5a37d1bd311556f52c7df058). Root cause: explorer did not associate .xlsx with Hi5Sheet, and no XLSX reader existed.

New candidate:
- Open a Hi5Sheet-exported .xlsx from Hi5Explorer or Hi5Sheet Ctrl+O / Open.
- Rebuild actual editable numeric/text cells and supported formulas, recalculate and validate the whole workbook. Strict bounded reader for canonical uncompressed Hi5Sheet-generated OOXML ZIPs; verify each part CRC and exact canonical re-export. Reject damaged or unsupported packages rather than silently stripping data. No arbitrary Excel/LibreOffice XLSX import yet: compressed files, shared strings, rich formatting, multiple sheets, decimals, non-supported formulas and other features remain future work.
- Original XLSX unchanged on open; Ctrl+S selects a native .h5sheet file; Ctrl+E exports XLSX again. Dirty native workbook protected before opening.
- Kernel self-test: round trip formulas, integer values and escaped/literal text, malformed ZIP rejection. Guest tests: reopen from picker and Explorer, cold reboot twice (including recovery), compare imported native payload CRC to persisted original; existing tests remain mandatory.

Manual: export a workbook with text, 12 and 30, and =A1+B1 yielding 42 (put label in a different cell); open XLSX from Explorer and Ctrl+O; verify values and formula bar; change A1 to 20, verify 50; Save As native copy and export a fresh XLSX; reboot and reopen. Existing Build 168 saving functions must remain working. DOCX import is still outstanding and not changed here. No production changes.
