# Teams screen sharing in the Editor
Objective: allow explicitly selected monitor sharing from Teams in the Editor, without automatic desktop access.
Branch: feat/apps-linux. Delivery: ask-on-risk; forecast ~300 authored lines. Runners: visor/session Cargo tests and portal integration checks.

## Specs
- S1: "quiero que evalues porque puede ser que en el editor en teams no me permite compartir pantalla"
- S2: "hace lo que sea para que ande" — implement the evaluated screen-sharing support. Safety constraint: user selects a monitor for each request; cancellation does not share. Runtime proof requires a graphical SOLH session.

## Tasks
- T1 [S1,S2] inline — implemented and locally verified; activation pending: fail-closed portal selector, packaging, and activation environment. Risk: items 2 and 5. Commit pending; preserve pre-existing dirty changes.
- T2 [S2] inline — implemented; focused RED/GREEN and independent probes passed: exact-origin Editor Teams desktop-video policy and CEF integration; preserve camera/microphone policy. Risk: item 2. Commit pending.
- T3 [S2] inline — partial; native runtime proof blocked: focused checks, independent verification, native proof when available, and documentation. Commit pending.

## Log
- L1: User: "quiero que evalues porque puede ser que en el editor en teams no me permite compartir pantalla"
- L2: User: "hace lo que sea para que ande"
- L3: CEF Alloy defaults to denial, not Chrome permission UI. Continuing desktop access does not itself provide a source picker. Wayland portal requires explicit interactive chooser and D-Bus activation environment. Use a dmenu-protocol selector wrapping slurp, matching only the monitor explicitly selected to a provided portal entry; supports old/new portal entry formats.
- L4: Inline route: units depend on one another; no independent parallel writer units. Existing worktree is extensively dirty. No unrelated changes will be staged or committed. Engram tools unavailable; mirror pending.
- L5: Known environment failures: native labwc harness fails XWayland ownership check; Node child processes fail EPERM. dom.test.mjs affected independently of this feature.

- L6: Selector tests observed missing-file RED, then GREEN for old/new portal entries, cancellation, unknown sources, window-only entries, and missing slurp. Pure Rust policy observed RED then 3/3 GREEN. CEF-enabled cargo check passed. Monitor video only; desktop audio omitted. Runtime remains pending.
- L7: Checks: pure visor 31/31 before verifier probe addition; focused policy 4/4 afterward. GUI visor compiles, 101 pass and one socket test fails. Minimal standalone UnixStream write independently returns OS1 PermissionDenied, explaining the socket failure. Session 134 pass, 3 ignored. JS 26 files pass, dom has known EPERM failures. Selector and structural tests pass.
- L8: Independent security verification found no implementation blockers, S1 met, S2 end-to-end unverified. Incorporated exhaustive permission-mask probes (0..255). Only requested masks 8 and 12 yield video-only8; unavailable portal always denies.
- L9: Native proof is blocked by this runtime's graphical/IPC restrictions. Activation requires installing updated solh-base (including slurp and portal configs), restarting the target SOLH session, and testing Teams sharing plus cancellation there. No remote destination or session was authorized; none accessed.
- L10: RDD assessment unavailable: current dirty worktree contains undeclared untracked files. No review receipt or approval claimed. Work-unit commits pending while runtime proof remains incomplete; unrelated pre-existing edits preserved. Engram mirror remains pending because tools are unavailable.
