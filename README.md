# ScreenLens

ScreenLens is a planned desktop assistant for asking AI about a visible part of your screen. The Windows proof of concept will let you press a global shortcut, drag a region over the active application, review the crop, and choose **Explain**, **Translate**, or **Fix Code**. A floating window will stream the answer and let you cancel the request.

## Project status

Phase 02 implements region selection on Windows. Use **Ctrl+Alt+Shift+S** or tray **Capture**, drag to select one region on the display under the pointer, and press **Esc** to cancel. The floating assistant shows the crop and its pixel dimensions. Use **Discard capture** to clear it. If the shortcut is unavailable, open tray **Settings** to retry registration. Closing the assistant returns it to the tray. Choose **Quit** to exit.

The automated checks passed. The Windows smoke test covered shortcut and tray capture, crop preview, Escape cancellation, repeat capture, and exclusion of ScreenLens windows. The dev session exited cleanly with no ScreenLens process remaining. Multi-monitor and mixed-DPI behavior still need live verification. See the [Phase 02 verification record](PLANS.md#phase-02--screen-capture-and-region-selection).

Windows 10 and 11 are the target platforms. macOS is planned and awaits verification. Linux is out of scope.

- [Development plan and environment inventory](PLANS.md)
- [Architecture and upstream references](docs/architecture.md)
- [Engineering and workflow rules](AGENTS.md)

## Windows development

Phase 01 requires Git, Node.js 26 LTS with npm, Rust stable with the Windows x64 MSVC target and the `rustfmt` and `clippy` components, Visual Studio C++ Build Tools with a Windows SDK, and Microsoft Edge WebView2 Runtime. Verify the currently documented requirements before setting up the project. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [Node.js releases](https://nodejs.org/en/about/previous-releases)

From a Windows x64 developer PowerShell in the repository root, run:

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

If Rust was installed without modifying PATH, prepend `$env:USERPROFILE\.cargo\bin` to the current session's PATH before running the build. Vite serves the frontend on the loopback interface during development. See the [common checks](PLANS.md#common-checks-after-scaffolding) for verification commands.

## Privacy and Gemini access

ScreenLens keeps capture pixels in memory. The Gemini phase will add an explicit **Send to Gemini** action for the reviewed crop and mode instructions. It will store the key you supply in Windows Credential Manager. ScreenLens itself requires no account. A Gemini project and compatible key are required for live AI requests. Use synthetic content for the PoC run. [Gemini API key guide](https://aistudio.google.com/docs/api-key), [Gemini API terms](https://aistudio.google.com/docs/terms)
