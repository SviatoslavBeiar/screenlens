# ScreenLens

ScreenLens is a planned desktop assistant for asking AI about a visible part of your screen. The Windows proof of concept will let you press a global shortcut, drag a region over the active application, review the crop, and choose **Explain**, **Translate**, or **Fix Code**. A floating window will stream the answer and let you cancel the request.

## Project status

Phase 01 is complete after local Windows verification. The tray's **Capture** and **Settings** actions open the assistant shell. **Ctrl+Alt+Shift+S** opens it from another application. If Windows cannot register the shortcut, the shell explains how to retry and tray Capture remains available. Closing the assistant returns it to the tray. Choose **Quit** from the tray to exit. The desktop smoke test verified tray Capture, clean process exit after Quit, shortcut activation from File Explorer, and conflict recovery. Screen selection and AI requests are still future phases. See the [Phase 01 verification record](PLANS.md#phase-01--project-foundation).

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

ScreenLens will keep captures in memory and send only the reviewed crop and mode instructions to Gemini when you choose **Send to Gemini**. The app will use a key you supply and store it in Windows Credential Manager. ScreenLens itself requires no account. A Gemini project and compatible key are required for live AI requests. Use synthetic content for the PoC run. [Gemini API key guide](https://aistudio.google.com/docs/api-key), [Gemini API terms](https://aistudio.google.com/docs/terms)
