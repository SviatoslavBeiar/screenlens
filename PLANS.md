# ScreenLens development plan

**Goal** — Ship one Windows proof-of-concept flow from shortcut to cancellable, streamed AI response in a floating window.

**Design** — Tauri 2 and Rust own desktop integration, screenshot processing, secure storage, and Gemini networking. React and TypeScript own the overlay and assistant UI. See [architecture and IPC contracts](docs/architecture.md).

Work in dependency order with one agent. Use the weekly allowance to get **Explain** working with a synthetic crop, then add Translate and Fix Code through the same provider path. Keep polish and optional features behind the Windows end-to-end gate. Update each phase with actual evidence and outstanding gaps. Begin Phase 01 only after approval. Obtain approval for required dependency installations before running them.

## Proposed repository layout

```text
ScreenLens/
  AGENTS.md, PLANS.md, README.md, .gitignore
  docs/architecture.md
  src/                         React views, typed IPC client, Vitest tests
  src-tauri/
    src/                       app state, commands, capture, credentials, ai/gemini
    capabilities/              app window permissions
    tests/                     offline integration tests and synthetic fixtures
  .github/workflows/ci.yml     Windows checks
  package.json                 Vite, Tailwind, TypeScript, and npm scripts
```

Use the standard Tauri frontend plus one Rust crate. Add individual modules as their phases land. Track `package-lock.json` and `src-tauri/Cargo.lock` when created.

## Phase 00 — Planning and Architecture

**Status** — Complete on 2026-12-17. **Depends on** — Repository and documentation access.

- [x] Inspect existing files, Git, and tooling. Record UI and build prerequisites and preserve existing work.
- [x] Create the five Phase 00 files with the compact layout, roadmap, architecture decisions, references, scope, and acceptance gates.
- [x] Verify file content, local links, whitespace, and Git ignore behavior for generated output and secrets. Confirm source assets and lockfiles remain eligible for tracking, and that Git shows only the intended documentation and ignore rules.

**Verification** — Use `git status --short --branch --untracked-files=all`, `git ls-files --stage`, and `git diff --check`. Check new files directly for whitespace because a normal diff omits untracked files. Use `git check-ignore -v -- <sample-path>` for ignore rules and confirm exit 1 for paths intended for tracking.

**Evidence** — The index was empty and Git showed five expected untracked files on `main`. Direct text checks passed for all five files, four local links resolved, and 18 ignore and trackability cases passed. Application build and runtime verification start in Phase 01.

### Windows environment inventory, 2026-12-17

| Check | Result |
| --- | --- |
| Repository | `D:\ScreenLens` started with only `.git`. `main` has no commits or staged files. A remote named `origin` is configured. |
| Host | Windows x64, build `26300.10251` as reported by the OS registry. Desktop behavior remains to be verified on the planned Windows 10 and 11 test configurations. |
| Available | Git `2.46.0.windows.1`, Node `26.13.1`, npm `11.20.0` via `npm.cmd`, and WebView2 Runtime `159.0.4402.55` registered. |
| Missing for Phase 01 | `rustup`, `rustc`, and `cargo` were absent from PATH and the default Cargo bin directory. Visual Studio installations exist, but `vswhere` did not find the x64 MSVC component and the registered Windows SDK root lacked SDK libraries. Install or repair the Desktop development with C++ workload with x64 MSVC and a Windows SDK, then set stable `x86_64-pc-windows-msvc` and enable `rustfmt` and `clippy`. |
| Later dependencies | Phase 03 live verification requires a user-provided Gemini API authorization key and a suitable configured model. Phase 10 needs an interactive mixed-DPI dual-display setup and access to Windows 10 and 11 test sessions. macOS hardware is deferred to Phase 14. |

## Phase 01 — Project Foundation

**Status** — Complete after local verification. **Depends on** — Phase 00, approval to proceed, approved Windows prerequisites and dependency setup.

- [x] Scaffold Tauri 2, React, TypeScript, Vite, Tailwind, and the first shadcn/ui components used by the app. Add lockfiles, strict frontend type checking, native configuration, and separate overlay and assistant capability definitions. Run without a separate backend.
- [x] Implement the tray, Rust-owned shortcut registration, recoverable conflict handling, and an assistant shell. Tray Capture reaches the same entry point as the global shortcut. Quit shuts down the process.
- [x] Add Vitest, offline Rust test entry points, and Windows x64 CI with read-only repository permissions and no live secrets. Accept when automated checks pass and a local smoke run proves background tray, shortcut from another app, collision handling, and clean quit.

**Verification** — `rustup show active-toolchain`, `rustup component list --installed`, and `npm.cmd run tauri info` for setup. Run the common checks below plus `npm.cmd run tauri dev` for the desktop smoke test.

**Local evidence** — Windows x64 build `26300.10251`. Installed Rust/Cargo `1.100.1` with `x86_64-pc-windows-msvc`, rustfmt `1.11.0-stable`, Clippy `0.1.100`, MSVC `19.44.35230.0` and Windows SDK `10.0.26100.0`. Reused Node `26.13.1`, npm `11.20.0` and WebView2 `159.0.4402.55`. A minimal Rust executable compiled, linked and ran. The clean npm install, TypeScript check, two Vitest tests, production frontend build, Rust formatting, Clippy, and two Rust tests passed. GitHub Actions needs a pushed revision to run remotely.

**Desktop smoke test** — `npm.cmd run tauri dev` launched the Windows app while a temporary process held `Ctrl+Alt+Shift+S`. The assistant reported the conflict and **Retry shortcut** restored registration after the other process released it. `Alt+F4` hid the assistant and the global shortcut reopened it from File Explorer. The user confirmed that tray **Capture** reopened the assistant and then selected tray **Quit**. The dev command exited with code `0`, and a Windows process check confirmed that smoke-test PID `5728` had exited and no `screenlens.exe` process remained.

## Phase 02 — Screen Capture and Region Selection

**Status** — Manual Windows capture and clean exit verified. Display-matrix acceptance remains open. **Depends on** — Phase 01 tray and window lifecycle.

- [x] Validate `xcap` against native geometry and a synthetic pixel grid. Verify that app windows stay out of the captured image. Evaluate the Windows fallback if geometry or capture remains unreliable.
- [x] Implement region drag, Escape, one capture session at a time, and native cropping. Validate negative origins, inverted drags, clamping, fractional scale, empty drags, and stale session IDs in Rust. Cancel selection on geometry changes and revalidate the display before cropping.
- [ ] Accept when a user can select on either display, cropped pixels match the test pattern at mixed DPI, no ScreenLens window appears in the crop, and repeated or cancelled sessions leave the shortcut usable. A denied capture gives a safe error or a redacted frame from the OS.

**Verification** — `cargo test --manifest-path src-tauri/Cargo.toml` and `npm.cmd run tauri dev`. Manually record display positions, scales, OS build, expected crop, observed crop, cancellation, and repeated captures. Use synthetic windows and discard images after checking.

**Local evidence** — The clean npm install, TypeScript, two Vitest tests, Vite build, Rust formatting, Clippy, and six Rust tests passed. A generated pixel grid verified exact PNG crop dimensions and boundary pixels. The user confirmed successful Windows checks for the global shortcut, tray Capture, crop preview, Escape cancellation, repeat capture, and exclusion of the assistant and overlay. The `npm.cmd run tauri dev` session exited with code `0`, and a Windows process check found no remaining `screenlens.exe` process.

**Remaining desktop checks** — Verify on a multi-monitor setup with mixed DPI, including a display left of or above the primary. The local host reported one attached display. The Rust geometry tests cover fractional scaling and negative origins, and live behavior on those layouts remains unverified.

## Phase 03 — Gemini API Integration

**Status** — Approved for the Windows PoC. Live cancellation remains unverified. **Depends on** — Phase 02 and access to a Gemini project for live verification.

- [x] Implement native key entry, replacement and removal, Windows Credential Manager, editable model configuration, and the Rust Gemini provider. Confirm image input, text output, and streaming in the test project.
- [x] Implement fixed prompts, bounded inline PNG requests, SSE parsing, deadlines, cancellation, and structured errors. Use a fake or loopback fixture for chunk splits, partial streams, offline behavior, quota, authorization, blocked output, and cancellation before and during a stream. CI uses offline fixtures.
- [ ] Accept when a developer-only live verification sends an explicitly approved synthetic crop with the user-provided key, receives text incrementally, and can cancel the stream. Verify missing or rejected keys, unavailable vault, and unsupported model are actionable. Record the model and outcome without storing credentials or payload data.

**Verification** — `cargo test --locked --manifest-path src-tauri/Cargo.toml` and `npm.cmd run tauri dev` for the approved live check using a native key prompt. Keep the synthetic live test separate from ordinary CI.

**Local evidence** — Clean npm install, TypeScript, three Vitest tests, Vite build, Rust formatting, Clippy, and 18 Rust tests passed. Loopback fixtures covered HTTP failures, deadlines, SSE boundaries, and cancellation. The Windows application launched, and the executable contains the native `ES_PASSWORD` edit control. Google documents image input and text output for `gemini-3.8-flash`. Models are configured per project and availability is confirmed through the live test. [Gemini 3.8 Flash](https://aistudio.google.com/docs/models/gemini-3.8-flash)

**Live verification** — With `gemini-3.5-flash-lite`, **Test connection** passed and Explain reached **Response complete** with a relevant analysis of the bundled synthetic image. The user confirmed key replacement, invalid credential handling, key removal, valid-key restoration, and connection after restoration. The previous dev session exited with code `0`. After relaunch, credential metadata and Settings confirmed persistence. Both authorized cancellation attempts completed before Cancel took effect, so live cancellation remains unverified. Offline cancellation and missing-credential tests passed. Earlier runs with `gemini-3.8-flash` produced a timeout and a provider rejection. Their cause remains unverified.

## Phase 04 — Floating AI Assistant

**Status** — Approved for the Windows PoC after user verification. **Depends on** — Phases 02 and 03 capture and provider contracts.

- [x] Add the floating crop preview, explicit **Send to Gemini** action, Explain, Translate with a target language, Fix Code, and result streaming. Add cancellation, progress, failure, and partial-result states.
- [x] Verify the reviewed crop, analysis modes, streaming, and capture and tray lifecycle on Windows. Verify the explicit send requirement with offline tests.
- [ ] Record a dedicated keyboard navigation check in the assistant. The manual report did not detail this case.

**Automated verification** — All common checks passed on Windows x64, including 8 Vitest tests and 19 Rust tests (18 unit, 1 capability integration). Coverage includes consent, exact crop bytes, streaming and cancellation against local fixtures, stale events, preview cleanup, missing credentials, and safe Markdown. Phase 04 automated checks made no live Gemini requests.

**Manual verification** — The user verified capture and preview, Explain on retry, Translate, Fix Code, incremental streaming and Markdown rendering, copy, live cancellation, capture again, discard, tray lifecycle, and Quit on Windows. The earlier Explain failure did not recur and its cause remains unverified. Multi-monitor and mixed-DPI verification remain open. The Phase 04 cancellation pass applies to the floating assistant. The Phase 03 synthetic cancellation result remains as recorded above.

## Phase 05 — Usability & UX Improvements

**Status** — Approved for the Windows PoC, including usability, neon overlay, Privacy Mode and startup lifecycle. **Depends on** — Phase 04.

- [x] Implement a compact resizable and draggable native assistant positioned beside the selection and clamped to the monitor work area. Persist size and pin.
- [x] Add expandable capture review, mode buttons, Ask and follow-ups, response scrolling and code copying. Bound questions, conversation and requests in Rust. Keep conversation in memory and require explicit consent for every request.
- [x] Implement Rust-owned configurable shortcuts with conflict recovery, reset and restart persistence. Persist mode and translation language. Add local numeric mode selection, Enter/Ctrl+Enter, Escape and accessible controls.
- [x] Accept usability and neon capture changes after common offline checks and user Windows approval. Preserve unresolved display-matrix and earlier failure evidence.
- [x] Add optional Privacy Mode, disabled by default, with a Rust-owned native protection toggle, saved preference, actual-status indicator and actionable failure states. The user confirmed manual verification passed.
- [x] Resolve the startup assistant window that remained white until interaction. The user verified startup without the blank window, both Settings and Capture as first interaction, Privacy Mode enabled and disabled, and existing functionality.

**Verification** — Common checks, plus user desktop verification with `npm.cmd run tauri dev` and synthetic screen content.

**Automated evidence** — All common checks passed, including a clean npm install, 12 Vitest tests, 22 Rust tests (21 unit and one capability integration), typecheck, Vite build, rustfmt, Clippy and whitespace checks. A frontend test timed out during concurrent compilation and passed on sequential reruns. New tests exercise signed work-area placement, shortcut rollback, preference compatibility, question and context bounds, conversation roles, keyboard isolation, code copying, capture-session cleanup, overlay dimensions, drag endpoints and Escape cancellation. No dependencies or lockfile changes were needed. All provider tests used offline fixtures.

**Manual evidence** — The user confirmed that the Phase 05 usability improvements and neon capture overlay were manually tested and approved on Windows. The report did not itemize individual cases or display configurations. Mixed DPI and multi-monitor verification remain open, as do the earlier Explain failure cause and Phase 04's dedicated keyboard-navigation check.

The final overlay styling regression passed typecheck, 12 Vitest tests, Vite build, all four targeted Rust capture tests and Git whitespace checks.

**Privacy Mode** — Windows-only implementation uses Tauri's native content protection on the assistant and reads Windows display affinity to confirm the applied state. Windows 10 version 2004 and later support exclusion from compatible capture APIs; earlier versions may blank the window. An unconfirmed state is explicitly identified. Capture-method compatibility varies. Local checks passed with 15 Vitest and 25 Rust tests (24 unit and one capability integration), typecheck, Vite build, rustfmt, Clippy and Git whitespace checks. The user confirmed manual verification passed; the report did not detail individual capture tools or display configurations.

**Startup window lifecycle** — The user confirmed that the first background/readiness fix did not resolve a white window that persisted until capture or tray Settings, even after frontend readiness. Normal close controls could not dismiss it. Win32 enumeration after user interaction showed a single responsive process with both assistant and overlay HWNDs hidden. Compared with approved commit `6291654`, Privacy Mode added a display-affinity mutation to the already-created hidden assistant during startup. The exact original compositor failure remains unconfirmed. The revised lifecycle creates the assistant only when requested, with saved size, pin and content protection supplied at creation. Native creation runs outside synchronous event handlers; presentation waits for both window creation and React readiness. Capture accepts an absent assistant and queues its crop placement for first presentation. Typecheck, Vite build, 16 Vitest and 28 Rust tests passed, including lazy creation, duplicate-request prevention and readiness ordering; rustfmt, Clippy and whitespace checks passed. A corrected dev startup registered the shortcut and logged `assistant created: false`; native enumeration confirmed no assistant HWND, only the hidden selection overlay and native helper windows. The diagnostic was stopped from the terminal and no ScreenLens or Vite process remained. The user confirmed PASS for startup without a blank window, Settings and Capture as first interaction, Privacy Mode enabled and disabled, and existing functionality. The report did not separately itemize tray Quit or display configurations.

## Phase 06 — SQLite, History & Local Persistence

**Status** — Complete and approved for the Windows PoC after user verification. **Depends on** — Phase 05.

- [x] Implement bundled SQLite in Rust, in the OS local app data directory, with versioned transactional migrations, foreign keys, bounded queries and off-thread operations.
- [x] Save only successful completed turns with explicit history consent. Make screenshots separately opt-in, store bounded PNGs with cascading deletion, and retain ordered follow-ups. Prevent duplicate completion and deleted-history resurrection.
- [x] Add Settings history controls, configurable retention, search, paginated list, safe detail display, rename, delete, clear and explicit restoration. Restore context only within current bounds; history navigation alone sends no provider request.
- [x] Pass common offline checks and user Windows verification of defaults, storage, restart, history management, restoration, deletion, Privacy Mode and startup/tray lifecycle. Preserve unresolved Phase 01–05 limitations.

**Verification** — Windows common checks passed for dependency installation, TypeScript, Vitest (20 tests), Vite build, Rust formatting, Clippy, Rust tests (34 unit and 1 capability integration test) and Git whitespace checks. The database tests use isolated temporary SQLite fixtures; provider tests use offline fixtures. The user confirmed completion of Phase 06 manual Windows verification, reported that the functionality works, and approved the phase. The report did not itemize individual cases or specify the Windows build or display setup. The broader Phase 10 verification matrix and outstanding Phase 01–05 limitations remain open.

**Privacy** — SQLite storage is unencrypted. Conversation history and screenshot storage are separate opt-ins, both disabled by default. Local database and SQLite sidecar files are excluded from Git.

## Phase 08 — Static Translation Overlay

**Status** — Implemented on the approved Phase 06 baseline. Manually verified and approved for the Windows PoC. The overlay stays fixed until dismissed and sends only recognized text with paragraph IDs after explicit consent. The former Phase 07 verification milestone moved to Phase 10 by user direction.

- [x] Reuse neon capture with a dedicated action and configurable shortcut. Require explicit review before local multilingual OCR and one text-only Gemini request.
- [x] Group related lines, sample local colors, infer alignment, validate paragraph IDs, clip translated blocks to the selected region, support cancellation and dismiss the separate lazy window before recapture.
- [ ] User Windows verification with synthetic English text and Ukrainian target (`uk`). Check silent startup, tray, assistant and shortcut activation, placement, multiline overflow, light and dark backgrounds, display scaling, dismissal, cancellation, repeat use, shortcut conflicts, previous modes, history, Pin, Privacy Mode and clean Quit.

**Manual evidence** — The user verified German-to-English translation again with adaptive backgrounds and paragraph grouping. Their screenshots showed spurious edge fragments, left-aligned text on a centered card and excessive background coverage. The user confirmed improved heading styling and centering, then reported undersized text, a detached final sentence and visible line masks. The user approved the revised overlay after manual Windows verification. The broader checklist above remains open where individual results were not reported.

**OCR evaluation** — Installed the official tessdata_fast 4.1.0 German, Polish and Ukrainian models alongside English. On one in-memory synthetic four-line sample, English alone misread diacritics and Cyrillic. English-first multilingual OCR missed Polish accents. Ukrainian → Polish → German → English matched all four sample lines. This small sample does not establish general accuracy.

**Automated checks** — Clean npm install, TypeScript, 27 Vitest tests, Vite build, rustfmt, Clippy, 46 Rust unit tests and one permissions integration test passed. Git whitespace checks passed. The local Tesseract 5.4.0 smoke test with all four recognition languages passed separately with `cargo test --locked --manifest-path src-tauri/Cargo.toml synthetic_ocr_via_pipes -- --ignored`. Provider checks used loopback fixtures. The final polish used offline fixtures. Multi-monitor and mixed DPI remain unverified.

## Phase 09 — Smart AI Overlay (Visual AI Annotations and Smart Actions)

**Status** — Implemented on the approved Phase 08 merge (f9597a0, PR #7, Windows checks passed). Approved for the Windows PoC after manual testing.

- [x] Add tray, assistant and configurable Ctrl+Alt+Shift+A activation, reviewed image consent, local OCR context, structured Gemini validation and a lazy, static annotation window.
- [x] Support code, multiple-choice questions, errors and logs, and general content. Keep copying local and require separate confirmation for each AI action. Cancel on dismissal and exclude Smart Overlay data from history.
- [x] Separate the click-through annotation surface from the movable panel. Fit the panel to the monitor work area and update the active connector on drag, collapse and selection.
- [ ] Verify silent startup, all launch paths, shortcut conflicts and reset, representative content including ambiguous questions, card placement on light and dark surfaces at different positions and scales, and explicit consent. Check cancellation, Escape, close, recapture, translation, assistant modes, history, Privacy Mode and clean tray Quit. Record OS build and display setup. Multi-monitor and mixed DPI remain unverified.

**Manual evidence** — The user verified programming code and multiple-choice analysis on Windows. The supplied examples show numbered highlights linked to a separate right-hand panel on dark and light backgrounds. Individual results for drag limits, click-through behavior, joint dismissal and the broader checklist above were not reported.

**Offline checks** — Clean npm install, TypeScript, 34 Vitest tests, Vite build, rustfmt, Clippy, 52 Rust unit tests, one permissions integration test, the separately run local Tesseract smoke test and Git whitespace checks passed. No live Gemini calls or interactive Windows tests by Codex.

## Phase 10 — Proof of Concept Verification & Executable Build

**Status** — Approved for the Windows PoC after the user confirmed successful manual verification of the Windows x64 portable release on the development machine. Based on `50a9801`; both Phase 09 workflows passed. Phase 10 CI is tracked on the feature PR. Individual manual cases and display settings were not reported. Clean-machine, Windows 10, multi-monitor, mixed-DPI and redistribution licensing checks remain open.

**Build host** — Windows 11 Home build 26300, Intel Core i5-13420H, approximately 16 GiB RAM. Rust and Cargo 1.100.1, x86_64-pc-windows-msvc, VS 2022 Build Tools, Node 26.13.1 and npm 11.20.0. No display configuration was verified.

**Local checks** — Clean npm install, TypeScript, Vite, rustfmt, locked Clippy with warnings denied, 53 locked Rust unit tests, one permissions test and the development OCR fixture passed. The translation readiness test passed five consecutive runs. Two full Vitest attempts during compilation had timeouts in settings, history or preview tests. Three focused runs of settings, history and translation passed. The complete suite passed with `npm.cmd run test -- --maxWorkers=1` (34 tests, original assertions and timeouts). The standard parallel suite also passed all 34 tests after compilation. Git whitespace checks passed. No live Gemini calls.

**Build and verification commands** — Follow [the portable instructions](README.md#windows-x64-portable-build). The build used `npm.cmd run tauri build -- --no-bundle -- --locked --offline` with cached crates. Run `cargo test --locked --manifest-path src-tauri/Cargo.toml synthetic_ocr_via_pipes -- --ignored` for the separate development fixture. The portable Rust fixture and four-language PowerShell smoke test use staged resources.

**Clean machine pending** — Use a separate Windows x64 profile or VM with WebView2 and no developer tools or Tesseract. Check the ZIP hash and extract to a path with spaces. Launch from another working directory. Check tray, shortcuts, capture, all four OCR languages, restart and Quit. Confirm no dependency download or developer server. Record Windows version, monitor geometry and scaling.

**Measured local build** — Unsigned ScreenLens 0.1.0 x64. The EXE is 14,653,440 bytes, the 68-file portable folder totals 153,238,466 bytes and the ZIP is 50,261,007 bytes. All ZIP file hashes matched. SHA-256 for this build:

```text
E0667E1C798318F9B32DF3B8878802C68E239DD3F4B5354ED7CC16EF42849EA7  screenlens.exe
B7FAC6772040029FAA1445AE68E28AE42007807E989AA878AEC56034204B21EB  SHA256SUMS.txt
2BF335264D170FA8ACF68D87A602B4D71BADF8BF573387DEBFE7FB0C2BB167BB  ScreenLens-windows-x64.zip
```

**Startup sample** — One process launch from the temporary directory with only System32 and Windows on PATH, no listener on port 1420 and WebView2 159.0.4402.72. WaitForInputIdle returned after 905 ms, a proxy for GUI initialization. After 15 seconds of settling the parent consumed 0 ms of measurable CPU over 15.016 seconds. Its working set was 28.5 MiB (4.9 MiB private bytes). Six WebView2 children summed to 368.0 MiB working set (160.7 MiB private bytes). Shared pages may be counted multiple times. Child CPU, time to usable tray, repeated capture cleanup and clean Quit remain unmeasured.

**OCR sample** — All 12 synthetic single-language TSV runs matched exactly. Median child launch through exit over three runs per language with System32-only PATH was 426 ms English, 452 ms German, 440 ms Polish and 201 ms Ukrainian. These exclude Rust hashing, image preparation and networking. The separate portable Rust test passed with all four models enabled. All four hashes matched official tessdata_fast 4.1.0. No Tesseract process remained after the smoke tests.

**Audit** — The packaged files contained no matching Gemini key signatures, private keys, local databases, screenshots or logs. Settings and database hashes matched before and after the startup sample. Offline review covered Windows vault access, opt-in storage, scoped capabilities, explicit consent, cancellation and overlay cleanup. The user confirmed successful portable operation on the development machine. The debug-only binding warning was corrected after the measured build; the sizes, timing and checksums above describe the original manually verified artifact. Review GPL/LGPL obligations before any external distribution.

- [x] Run common checks, build the local executable and launch outside the dev server.
- [x] User manual verification and approval of the portable Windows PoC on the development machine.
- [ ] Confirm Phase 10 CI on the feature PR and record the actual runner build.
- [ ] Verify shortcut from a browser, editor, and PDF viewer, tray recovery and quit, overlay exclusion, 100% and mixed 125%/150% DPI, a secondary display left or above primary, and repeated sessions. Check cancel before and after sending, bad key, blocked capture, simulated quota and offline, and three-mode live streaming with synthetic content.
- [ ] Verify no screenshot files or app logs with sensitive content appear, the key is held by the native vault, and only the intended crop and prompt go to Gemini after approval in the UI. Record checks per Windows version and mark unavailable setups unverified. Complete the milestone when the Windows matrix and PoC flow pass.
- [ ] Include Ask, follow-up, preference restoration and configured shortcuts in the end-to-end verification.
- [ ] Repeat the privacy and screenshot-file checks with history disabled, then verify explicitly enabled SQLite storage, retention, restoration and deletion behavior.

**Verification** — Common checks, `npm.cmd run tauri build -- --no-bundle`, and the documented manual matrix on Windows 10 and 11.

### Common checks after scaffolding

```powershell
npm.cmd ci
npm.cmd run typecheck
npm.cmd run test
npm.cmd run build
cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
git diff --check
```

Phase 01 defines `typecheck` as a no-emit TypeScript check and `test` as a single Vitest run. `npm.cmd ci` requires the lockfile and approval for local dependency installation. CI compile and test evidence does not substitute for interactive capture and tray checks.

## Later milestones

| Milestone | Scope and exit criterion |
| --- | --- |
| Phase 11 — Advanced AI Features & Custom Prompts | Evaluate OCR and reusable prompts with explicit consent and cancellation. |
| Phase 12 — Additional AI Providers | Verify each new provider separately against the provider and security contracts. |
| Phase 13 — Production Hardening | Validate OS support floors, capture reliability, secure defaults, accessibility and recovery. Verify targeted failures and review provider terms for the intended audience. |
| Phase 14 — macOS Compatibility | Verify capture permissions and denial, Retina and multiple displays, overlay behavior, global shortcut and Keychain on real hardware. Record OS and architecture coverage. |
| Phase 15 — Packaging & Release | Build and test installers and signed binaries. Validate signing and notarization for verified macOS targets. Approve supported platform matrix, provider terms, privacy copy, release and rollback process, and any update mechanism before publication. |
