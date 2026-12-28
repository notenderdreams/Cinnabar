# Cinnabar

> Read, organize, annotate, and understand PDFs in one focused workspace.

<p align="center">
  <img src="assets/preview.png" alt="Cinnabar reader and annotation workspace" width="100%" />
</p>

Cinnabar is a desktop PDF reader made for focused reading, study, and review. The existing Tauri application remains available while a native Rust/GPUI desktop port is in progress.

## Native transition

The native workspace can open PDFs, show and reopen library documents, restore reading progress, and ask Codex CLI about the active page. It is not yet a replacement for the Tauri application: highlights and chats are temporary, and notebook editing, annotation persistence, PDF export, and settings have not been ported. Assistant execution and cancellation have mock CLI coverage; live provider operation has not been verified as part of this transition.

The native library uses the existing desktop library database, but browser localStorage and IndexedDB data are not automatically migrated. See [DEVELOPMENT.md](DEVELOPMENT.md#native-gpui-workspace) for setup and limitations.

## Existing Tauri application

- **Organize** — Find files, save favorites, and reopen recent reads.
- **Read your way** — Change the layout, zoom, colors, and brightness.
- **Mark and explain** — Highlight, draw, add notes, or ask for an explanation.
- **Capture and save** — Collect snippets, copy pages, and save your finished work.

Press `?` inside the app at any time to see all shortcuts and gestures.

## Contributing

Setup and contribution instructions are available in [DEVELOPMENT.md](DEVELOPMENT.md).
