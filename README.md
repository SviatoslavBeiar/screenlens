# ScreenLens

ScreenLens is a planned desktop assistant for asking AI about a visible part of your screen. The Windows proof of concept will let you press a global shortcut, drag a region over the active application, review the crop, and choose **Explain**, **Translate**, or **Fix Code**. A floating window will stream the answer and let you cancel the request.

## Project status

Phase 00 planning and architecture are complete. The repository currently contains documentation and Git ignore rules. Windows 10 and 11 are the target platforms. macOS is planned and awaits verification. Linux is out of scope.

- [Development plan and environment inventory](PLANS.md)
- [Architecture and upstream references](docs/architecture.md)
- [Engineering and workflow rules](AGENTS.md)

## Planned development setup

Phase 01 requires Git, Node.js 26 LTS with npm, Rust stable with the Windows x64 MSVC target and the `rustfmt` and `clippy` components, Visual Studio C++ Build Tools with a Windows SDK, and Microsoft Edge WebView2 Runtime. Verify the currently documented requirements before setting up the project. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [Node.js releases](https://nodejs.org/en/about/previous-releases)

## Privacy and Gemini access

ScreenLens will keep captures in memory and send only the reviewed crop and mode instructions to Gemini when you choose **Send to Gemini**. The app will use a key you supply and store it in Windows Credential Manager. ScreenLens itself requires no account. A Gemini project and compatible key are required for live AI requests. Use synthetic content for the PoC run. [Gemini API key guide](https://aistudio.google.com/docs/api-key), [Gemini API terms](https://aistudio.google.com/docs/terms)
