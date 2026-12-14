# Aira - design-coder

- Frontend structure: `src/` — components (panels, dialogs, tabs), `store.ts` (Zustand), `ipc.ts` (command layer to Rust), `lib/` (runners, identity, usage, AI providers), `assets`.
- Component system the plan must call out exactly, not re-specify: `DESIGN.md` › Components (Buttons, Chips/Status Dots, Inputs, Segmented Control, Popovers/Menus/Dialogs, Navigation, Space Card, Project Bracket/Bar). Controls 24–28px tall, corners 6–10px, flat tonal surfaces (no shadow on anything at rest).
- Tokens: Signal Blue = action/focus only; Channel Hues = project identity only; Running Green/Fault Red/Attention Amber = status only, never decorative (`DESIGN.md` › Named Rules).
- WCAG 2.2 AA required: contrast, keyboard operation, visible focus, reduced-motion.
- Depth: `DESIGN.md` in full, `claude/repo-map.md`.
