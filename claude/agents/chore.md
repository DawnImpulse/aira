# Aira - chore

- Commits: `type(scope): message`, e.g. `feat(scripts)`, `fix(agents)`, `docs(todo)`, `ci(release)`.
- Release: `.github/workflows/release.yml` — conventional commits decide the version bump (`feat`→minor, `fix`/`perf`→patch, breaking→major) for commits touching `src/`, `src-tauri/`, `bun.lock`; signs and notarizes the DMG; publishes to GitHub releases. Don't hand-bump versions.
- Plans: `plans/NNN-name.md`, numbered — approved and saved there before implementation starts.
- `TODO.md` kept by hand: Open `- [ ] What · ~YYYY-MM-DD`; Done `- [x] What · vX.Y.Z · YYYY-MM-DD`.
- Don't touch `dist/`, `node_modules/`, `src-tauri/target/` — build artifacts.
