# ScreenLens
<table>
  <tr>
    <td><img src="https://github.com/user-attachments/assets/af69577b-84d2-4383-b156-0ee461889460" alt="image 1" /></td>
    <td><img src="https://github.com/user-attachments/assets/013d5421-add1-4663-abf1-f843280a342f" alt="image 2" /></td>


  </tr>
</table>
 <table>
  <tr>
  <td><img width="681" height="872" alt="image" src="https://github.com/user-attachments/assets/9bc2060f-7260-46cd-9fdb-79f42fbd4dac" /></td>
  <td><img width="677" height="878" alt="image" src="https://github.com/user-attachments/assets/0add2ebc-abcd-46ec-bdfa-ffc59011a0e8" />
</td>


  </tr>
</table>


ScreenLens is a Windows desktop proof of concept for asking AI about a visible part of your screen. Press the configurable global shortcut, drag a region over the active application, and review the crop. Choose **Explain**, **Translate**, **Fix Code** or **Ask**, then select **Send to Gemini**. The floating assistant streams the response and supports cancellation, copying and follow-up questions within the current capture.

## Translation Overlay

![German original Mein Tag beside the English ScreenLens translation My Day](docs/images/translation-overlay-comparison.webp)

Translate text in place without changing the underlying app. Use **Translate Overlay** from the tray or assistant, or press **Ctrl+Alt+Shift+T**. The shortcut can be changed or reset in Settings. Select text, review the crop and choose a target language tag such as `uk` for Ukrainian. The field starts with your saved translation language. **Translate text with Gemini** runs local recognition and sends only recognized text grouped into paragraphs with their IDs in one request to the configured model. The crop stays local. This flow skips SQLite history even when storage is enabled.

Press **Esc** while the overlay has focus or click **×** to dismiss it. The overlay samples background colors locally, covers each paragraph with one rounded background and fits the translated text to its combined bounds. It estimates alignment and heading weight from the original lines. It stays fixed when the source moves or scrolls. Select a fresh region to update it. Leave a small margin around text. Dense layouts and long translations can require scrolling within a block. Recognition and placement depend on text size, contrast and layout. Decorative edges can still be mistaken for text, and textured backgrounds can show seams.

For development only, ScreenLens looks for Tesseract at `%ProgramFiles%\Tesseract-OCR\tesseract.exe`. Install with `winget install --id UB-Mannheim.TesseractOCR -e --source winget`. The app uses available Ukrainian, Polish, German and English models in that order. Place the corresponding `ukr`, `pol`, `deu` or `eng` `.traineddata` files in Tesseract’s `tessdata` directory. At least one is required. [Official Tesseract models](https://github.com/tesseract-ocr/tessdata_fast/tree/4.1.0)

The existing **Translate** mode continues to use the reviewed image directly.

## Smart AI Overlay

Press **Ctrl+Alt+Shift+A** or choose **Smart AI Overlay** in the assistant or tray. Change or reset the shortcut in Settings. Select the content you want to analyze. Review the crop before choosing **Analyze image with Gemini**. This sends the image and available local OCR context to Google Gemini once. Smart Overlay skips history, even when enabled.

Gemini automatically classifies the selection as code, a quiz, logs or general content. Select a numbered annotation to inspect the finding and its contextual actions. Red indicates errors, amber warnings or uncertainty, green supported suggestions and cyan information. The panel opens outside the selection when space permits. Drag its header to reposition it or collapse it to keep just the controls. The connector arrow follows the panel as you drag it and points to the selected annotation. The drawing layer passes clicks to the application underneath. The overlay stays fixed until dismissed with **Esc** while the panel has focus or **×**. Recapture after scrolling or moving the source.

Copying text is local. Review generated fixes and commands before using them. ScreenLens never runs them or submits answers. Each **Ask Gemini** action needs a separate **Send to Gemini** confirmation and shares the summary and selected finding without resending the image. Limited context can produce incomplete results. Both Smart windows request the saved Privacy Mode setting, which cannot guarantee exclusion from all capture tools or protect the underlying app.

### Code analysis

ScreenLens flags two potential errors in a Java loop. The panel explains why starting the index at 1 skips the first element and suggests `int count = 0;`. **Copy fix** copies the correction without editing the source.

![Two numbered Java code errors with an arrow to the initial index and a suggested correction in the panel on the right](docs/images/smart-overlay-code.webp)

### Educational questions

ScreenLens highlights the predicted answer and explains why “Good evening” fits an 8 pm arrival. The answer remains unselected. Choose **Explain further** to review a follow-up before sending it.

![A green arrow connects the quiz explanation to the unselected Good evening option](docs/images/smart-overlay-quiz.webp)

## Project status

**Phase 10 — Windows portable build** is manually verified on the development machine and approved for the Windows PoC. The local unsigned 0.1.0 x64 build launched without Vite. All 34 frontend tests, 53 Rust unit tests, permissions and both OCR fixtures passed. The EXE is 13.97 MiB and the complete distribution is 146.14 MiB (47.93 MiB zipped). See [measurements, checksums and test limitations](PLANS.md#phase-10--proof-of-concept-verification--executable-build). A clean machine, Windows 10, multiple monitors and mixed DPI still need testing. Redistribution licensing review remains outstanding. The measurements describe the manually verified build before the debug-only warning fix.

**Phase 09 — Smart AI Overlay** was manually tested and approved for the Windows PoC. The code and quiz examples above show the separate panel and numbered highlights. Offline checks passed. Multi-monitor and mixed-DPI placement remain unverified.

**Phase 08 — Static Translation Overlay** was manually verified and approved for the Windows PoC, including German-to-English translation. Multi-monitor and mixed-DPI placement remain unverified. Phase 10 covers the portable build and remaining Windows checks.

Phase 06 is approved for the Windows PoC after the user confirmed manual verification. It adds opt-in local SQLite history and separately opt-in screenshot storage, search, rename, retention, deletion and restoring saved conversations. Both storage preferences default to off, and the SQLite database is unencrypted. The common automated checks passed with 20 frontend tests and 35 Rust tests. The broader Windows verification matrix remains open. See [Phase 06](PLANS.md#phase-06--sqlite-history--local-persistence).

Phase 05 adds the compact floating assistant, pin, expandable preview, cyan neon capture overlay, Ask, in-memory follow-ups, response/code copying, configurable shortcuts and saved preferences. The user manually tested and approved the usability and overlay changes on Windows. Automated checks passed with 12 frontend and 22 Rust tests. Multi-monitor and mixed-DPI verification remain open. See [Phase 05](PLANS.md#phase-05--usability--ux-improvements).

The optional Privacy Mode extension and lazy assistant initialization are approved for the Windows PoC. Use the eye icon or Settings to enable Windows content protection for the assistant window. The preference defaults to off and is saved locally. Compatible capture tools may exclude the window or show blank content; other methods may still capture it. The user verified startup without a blank window, Settings and Capture as first interaction, both Privacy Mode states and existing functionality. All 16 frontend and 28 Rust tests passed. The exact original compositor failure remains unconfirmed. [Windows display affinity](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)

Phase 04 is approved for the Windows PoC. The user verified capture and preview, Explain on retry, Translate, Fix Code, streaming and Markdown, copy, live cancellation, capture again, discard, tray lifecycle, and Quit. The earlier Explain failure did not recur and its cause remains unverified. Windows automated checks passed with 8 frontend and 19 Rust tests. See the [Phase 04 verification record](PLANS.md#phase-04--floating-ai-assistant).

Phase 03 is approved for the Windows PoC. `gemini-3.5-flash-lite` passed live connection and synthetic Explain checks. Windows verification covered clean exit, credential persistence, replacement, invalid credential handling, removal, restoration, and connection after restoration. Live cancellation remains unverified because generation finished before Cancel took effect. See the [Phase 03 verification record](PLANS.md#phase-03--gemini-api-integration).

Phase 02 implements region selection on Windows. Use **Ctrl+Alt+Shift+S** or tray **Capture**, drag to select one region on the display under the pointer, and press **Esc** to cancel. The floating assistant shows the crop and its pixel dimensions. Use **Discard capture** to clear it. If the shortcut is unavailable, open tray **Settings** to retry registration. Closing the assistant returns it to the tray. Choose **Quit** to exit.

The automated checks passed. The Windows smoke test covered shortcut and tray capture, crop preview, Escape cancellation, repeat capture, and exclusion of ScreenLens windows. The dev session exited cleanly with no ScreenLens process remaining. Multi-monitor and mixed-DPI behavior still need live verification. See the [Phase 02 verification record](PLANS.md#phase-02--screen-capture-and-region-selection).

Windows 10 and 11 are the target platforms. macOS is planned and awaits verification. Linux is out of scope.

- [Development plan and environment inventory](PLANS.md)
- [Architecture and upstream references](docs/architecture.md)
- [Engineering and workflow rules](AGENTS.md)

## Windows x64 portable build

Extract the entire ZIP into a writable, trusted folder. Keep `screenlens.exe`, `ocr/` (Tesseract, 26 DLLs, TSV config, notices and four models), `licenses/`, `ocr.sha256` and `SHA256SUMS.txt` together. Exit any development instance first. From the repository root after packaging:

```powershell
& '.\target\ScreenLens Portable\screenlens.exe'
```

The app starts in the tray. Windows x64 and Microsoft Edge WebView2 Runtime are required. The frontend is embedded. No Vite server, build tools or system OCR installation is needed by design. Gemini actions require connectivity, your own key and a configured model. Portable refers to the application files. The app still uses your existing Windows profile, Credential Manager and history preferences, including configured retention. Privacy Mode only affects compatible capture methods.

### Rebuild locally

Use PowerShell 7 in an x64 Visual Studio developer shell with the prerequisites below. On the build machine install the [UB Mannheim 5.4.0.20240606 x64 build](https://github.com/UB-Mannheim/tesseract/releases/download/v5.4.0.20240606/tesseract-ocr-w64-setup-5.4.0.20240606.exe) including English and the standard configs. Check the installer with `Get-FileHash` against the [WinGet manifest](https://github.com/microsoft/winget-pkgs/blob/master/manifests/u/UB-Mannheim/TesseractOCR/5.4.0.20240606/UB-Mannheim.TesseractOCR.installer.yaml) SHA-256 `C885FFF6998E0608BA4BB8AB51436E1C6775C2BAFC2559A19B423E18678B60C9`. Move previous portable output and ZIP aside before packaging.

```powershell
npm.cmd ci
npm.cmd run tauri build -- --no-bundle -- --locked
.\scripts\portable.ps1
.\scripts\test-portable-ocr.ps1
cargo test --locked --manifest-path src-tauri/Cargo.toml portable_ocr -- --ignored
```

Use `-OcrRoot 'path to Tesseract'` for a nonstandard build input. Packaging downloads missing models only from [tessdata_fast 4.1.0](https://github.com/tesseract-ocr/tessdata_fast/tree/4.1.0) and checks every OCR input against [the pinned manifest](scripts/ocr.sha256). The application never downloads OCR resources. Restore a complete distribution if checks fail. The ZIP is `target/ScreenLens-windows-x64.zip`. Keep it local pending [license review](docs/ocr-licenses/NOTICES.txt) and Windows verification.

## Windows development

Phase 01 requires Git, Node.js 26 LTS with npm, Rust stable with the Windows x64 MSVC target and the `rustfmt` and `clippy` components, Visual Studio C++ Build Tools with a Windows SDK, and Microsoft Edge WebView2 Runtime. Verify the currently documented requirements before setting up the project. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/), [Node.js releases](https://nodejs.org/en/about/previous-releases)

From a Windows x64 developer PowerShell in the repository root, run:

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

If Rust was installed without modifying PATH, prepend `$env:USERPROFILE\.cargo\bin` to the current session's PATH before running the build. Vite serves the frontend on the loopback interface during development. See the [common checks](PLANS.md#common-checks-after-scaffolding) for verification commands.

## Privacy and Gemini access

ScreenLens keeps desktop captures and conversations in memory by default. **History & Storage** in Settings controls optional local history and screenshot saving. The SQLite database is in the Windows local app data directory, typically `%LOCALAPPDATA%\com.screenlens.desktop\history.sqlite3`. Privacy Mode does not encrypt the database; deletion is logical. **Send to Gemini** shares the exact reviewed crop and explicit follow-ups share completed conversation context. History loading and restoration do not contact Gemini. For developer verification, **Send synthetic image to Gemini** in Settings shares the bundled sample. Enter your key in the native dialog and save a model ID available to your project. The key stays in Windows Credential Manager. [Gemini API key guide](https://aistudio.google.com/docs/api-key), [Gemini API terms](https://aistudio.google.com/docs/terms)

History stores completed exchanges after opt-in. Screenshots are saved with new conversations only when separately enabled. Use **History** in the assistant header to search or reopen saved responses. Conversations without a saved screenshot remain readable and require a new capture for image-based follow-up. Retention uses last activity (30 days by default, with 7 days, 90 days and unlimited also available), checked at startup and when saving enabled history settings. Turning history off keeps existing records. Removing saved screenshots or clearing history deletes stored records; any active capture or conversation in memory can still be discarded separately.
