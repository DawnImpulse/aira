# Aira - ui-builder

- Frontend layout: `src/` holds components (panels, dialogs, tabs), `store.ts` (Zustand), `lib/` (runners, identity, usage, AI providers). Add new commands to `ipc.ts`, not ad-hoc `invoke` calls.
- Use the existing component vocabulary, don't re-derive it: Buttons, Chips/Status Dots, Inputs, Segmented Control, Popovers/Menus/Dialogs, Navigation, Space Card, Project Bracket/Bar (`DESIGN.md` › Components). Controls 24–28px tall, corners 6–10px.
- Tokens only, no new colors: Signal Blue = action/focus; Channel Hues = project identity only; Running Green/Fault Red/Attention Amber = status only (`DESIGN.md` › Named Rules: Channel Rule, Signal Rule).
- No webfonts in-app — system UI font + SF Mono only (`DESIGN.md` › Named Rules: Native Type Rule).
- Resting surfaces never get a shadow (`DESIGN.md` › Float-Only Rule); step tone or add a Hairline instead.
- WCAG 2.2 AA: contrast, keyboard operation, visible focus, reduced-motion.
- Don't touch `dist/`, `node_modules/`, `src-tauri/target/` — build artifacts. AI provider keys live only in the macOS Keychain; nothing is sent to an AI provider until the user explicitly acts.
- Depth: `DESIGN.md` § 5 Components, § 6 Do's and Don'ts, `claude/repo-map.md`.
