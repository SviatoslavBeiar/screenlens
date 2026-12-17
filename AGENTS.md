# ScreenLens engineering rules

- Read `PLANS.md` and `docs/architecture.md` before changing scope or behavior. Work on one approved phase at a time with a single agent unless explicitly authorized otherwise.
- Preserve existing work. Inspect Git state before editing. Obtain approval before installing dependencies, committing, pushing, merging, or starting the next phase.
- Keep the app local-first. Rust owns native operations, capture and image processing, credentials, and provider calls. React owns presentation and interaction through typed, narrowly scoped Tauri IPC.
- Keep platform adapters small. Verify Windows behavior on the builds and display setups you report. Treat macOS compatibility as pending platform verification.
- Keep secrets out of webviews, config files, logs, fixtures, and Git. Store credentials in the OS vault. Keep screenshots in memory and require explicit consent before provider upload. Respect OS capture restrictions.
- Treat captured content and model output as untrusted. Render Markdown safely and require explicit user control over any external action.
- Prefer small changes and targeted tests. Follow upstream docs for dependency decisions. Record commands, manual evidence, and gaps in `PLANS.md` before marking a phase complete.
