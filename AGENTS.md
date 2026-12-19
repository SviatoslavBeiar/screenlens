# ScreenLens engineering rules

- Read `PLANS.md` and `docs/architecture.md` before changing scope or behavior. Work on one approved phase at a time with a single agent unless explicitly authorized otherwise.
- Preserve existing work. Obtain approval before installing dependencies or starting the next phase.
- Keep the app local-first. Rust owns native operations, capture and image processing, credentials, and provider calls. React owns presentation and interaction through typed, narrowly scoped Tauri IPC.
- Keep platform adapters small. Treat macOS compatibility as pending platform verification.
- Keep secrets out of webviews, config files, logs, fixtures, and Git. Store credentials in the OS vault. History and screenshots are local opt-ins, with screenshot storage separately disabled by default. Require explicit consent before provider upload. Respect OS capture restrictions.
- Treat captured content and model output as untrusted. Render Markdown safely and require explicit user control over any external action.
- Follow upstream docs for dependency decisions.

## Git workflow

- Start each phase from an up-to-date `main` with a clean working tree. Use one feature branch and one PR per phase. Use `feature/phase-02-screen-capture` for Phase 02.
- Keep changes focused on the current phase and keep tests with the implementation they cover. Each commit must build and pass the relevant tests.
- Use Conventional Commits such as `feat(capture): ...` and `fix(shortcut): ...`. Prefer one commit per completed phase unless multiple commits provide meaningful separation.
- Obtain explicit user approval before committing, pushing, merging, squashing, or rewriting Git history. Merge only after required CI checks pass.

## Manual Verification

- The user performs interactive desktop verification. Use Computer Use and make live AI requests only with explicit authorization for each.
- Run all applicable automated checks. Provide application launch commands and a concise manual checklist with expected results, then wait for the user's results.
- Record commands, confirmed results, Windows builds and display setups, and outstanding gaps in `PLANS.md`. Leave unverified acceptance criteria open.
