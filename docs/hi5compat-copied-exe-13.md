# EXE13 — cooperative copied guest and native Tab navigation

EXE12 passed with 3492 API calls and 324/348 imports. It freed the guest after capturing the client. EXE13 owns the verified source bytes and mapped image until close, saves the genuine CPL3 frame at empty GetMessage, and restores the native page tables between turns. Focused native Tab input posts a real WM_KEYDOWN to the focused child and resumes the existing application message loop. The shared IsDialogMessage implementation handles focus navigation; the next empty GetMessage yields again and refreshes the existing native window surface. No fake GetMessage, restart or hard-coded dialog coordinates.

Qualification: retain all EXE12 shell and transfer gates, switch to Explorer and back, send two actual Tab keys, require different focus handles, new completed API calls and another native repaint on each turn. Capture live screenshot. Close must release source/image and compatibility state. Block competing legacy compatibility launches while this single guest owns shared runtime. Pinned offline PuTTY only; full typing, mouse routing, timer/background scheduling, graceful WM_CLOSE, concurrent Windows guests and networking remain unqualified. This is a bounded input pilot, not general Windows application support.

Status: implementation pending CI.
