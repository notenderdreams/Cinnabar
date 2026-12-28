# AGENTS.md

## Project

Cinnabar is a desktop PDF reader and annotation studio transitioning from Tauri to a native Rust/GPUI application. The existing Tauri application uses React 19, TypeScript, Vite, PDF.js, and Tailwind CSS 4; it remains available during the transition. The native port is incomplete. Desktop targets are macOS, Windows, and Linux; browser deployment and mobile are not supported. Vite serves and builds the Tauri frontend, not a browser product.

Use Bun for all JavaScript dependency and script commands. Keep the existing Vite and Tauri setup unless the task explicitly requires an architectural change.

Keep repository automation and AI-agent configuration universal. Shared instructions and scripts must work for any agent that can read this repository and run the documented commands; keep agent-specific hooks or settings out of the project unless the user explicitly requests them.

## Unfamiliar features

Before implementing an unfamiliar feature, search GitHub, npm, and crates.io for existing open-source projects and libraries that solve similar problems. Read relevant documentation and implementations, then compare approaches for project fit, licensing, maintenance, cross-platform support, and integration complexity. Summarize the options and explain the chosen approach before coding. Implement from scratch only after this research shows why reusing or adapting an existing solution is unsuitable.

## Commands

```sh
bun install
bun run dev                  # Tauri desktop app
bun run dev:frontend         # Frontend dev server for Tauri, with generated bindings
bun test
bunx tsc --noEmit
bun run build:frontend
bun run build

cargo run -p cinnabar-desktop
cargo run -p cinnabar-desktop -- "/path/to/document.pdf"
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

cargo test --manifest-path src-tauri/Cargo.toml
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

`bun run generate:bindings` regenerates the ignored `src/lib/bindings.ts` file. `dev:frontend` and `build:frontend` already run it.

See `DEVELOPMENT.md` when setup, build prerequisites, or release output details are needed.

## Code map

- `crates/cinnabar-desktop/`: native GPUI shell, library, and reader.
- `crates/cinnabar-pdf/`: native PDF metadata, text selection, and bounded rendering; PDFKit on macOS and PDFium on Windows/Linux.
- `crates/cinnabar-core/`: shared library persistence and AI implementation used by desktop adapters.
- `src/App.tsx`: application orchestration and top-level reader state.
- `src/components/`: UI implementations grouped into viewer, annotations, dashboard, layout, modals, settings, AI, and shared UI folders.
- `src/hooks/`: stateful PDF, document session, page mutation, annotation, snippet, keyboard, theme, and AI behavior.
- `src/lib/`: domain implementations for PDF operations, annotations, AI, storage, snippets, media, and themes; shared types and generated bindings.
- `src/utils/tauriBridge.ts`: public desktop interface; `src/utils/tauri/` owns native calls grouped by capability.
- `tests/`: Bun tests for PDF behavior, persistence, rendering helpers, and state transitions.
- `src-tauri/src/app.rs`: Tauri setup and Specta export.
- `src-tauri/src/app/menu.rs`: native application menu definitions.
- `src-tauri/src/commands/`: Tauri command adapters grouped by domain.
- `src-tauri/src/commands/mod.rs`: the complete native command inventory.
- `src-tauri/src/documents/`: file reads and writes, data types, and bounded directory scanning.
- `src-tauri/src/pdf/` and `src-tauri/src/media.rs`: PDF page processing, fingerprints, and image encoding.
- `src-tauri/capabilities/`: desktop permissions.

Ask the user before adding any new UI element. Keep the notebook clean, without additional headers, bottom bars, or decorative outlines.

For the Tauri UI, use `src/index.css` as the source of truth when changing styles. Preserve accessibility, keyboard focus, and equivalent light/dark behavior in both applications.

## Native boundary

Tauri UI code accesses native behavior through `src/utils/tauriBridge.ts`. Use native desktop behavior for product workflows. Do not add browser file pickers, download links, or browser-only fallback implementations. Keep Tauri imports and local-path access in bridge modules rather than components. Retain DOM, canvas, PDF.js, and IndexedDB behavior used by the Tauri webview; these are desktop implementation tools. The GPUI desktop uses shared core modules directly rather than the Tauri bridge.

When adding or changing a Rust command:

1. Put it in the matching `src-tauri/src/commands/` module.
2. Derive Specta types for command inputs and outputs.
3. Register it once in `commands::specta_builder()`.
4. Regenerate bindings; never hand-edit `src/lib/bindings.ts`.
5. Adapt the generated command in `tauriBridge.ts` if the UI needs normalization.

Keep command adapters focused on Tauri inputs and outputs. Put document processing and persistence in the matching native domain module, use borrowed inputs when ownership is unnecessary, and expose only the visibility needed by callers.

Use `anyhow` with context for internal Rust failures. Keep Tauri boundary errors serializable. Treat expected outcomes such as a closed dialog, missing optional tool, or user cancellation as normal domain results rather than unexpected errors.

Keep package, Cargo, and Tauri versions aligned when changing the application version.

## Cross-platform desktop behavior

Preserve macOS, Windows, and Linux support in native changes. Prefer Tauri APIs and Rust standard-library abstractions over platform-specific shell commands. When platform-specific behavior is unavoidable, isolate it behind `cfg` branches, retain a supported path for each desktop platform, and test the affected platform when available.

## PDF and persistence invariants

- In the Tauri frontend, reuse the configured PDF.js worker from `src/lib/pdf/pdfWorker.ts`.
- Keep expensive PDF loading and rendering lazy and cancelable. Clean up PDF.js loading tasks, render tasks, observers, timers, object URLs, and event listeners.
- Avoid eagerly rendering every page or every library cover. Library and thumbnail work must remain bounded for large documents and directories.
- Keep app chrome styling separate from rendered PDF content and preserve existing PDF page filter behavior.
- Route Tauri frontend reads, writes, dialogs, directory scans, and clipboard operations through the bridge.
- Preserve localStorage keys, IndexedDB records, annotation JSON, recent-document data, and saved-directory formats. Include an explicit migration when a stored shape must change.
- Do not assume browser localStorage or IndexedDB data has migrated to the native port. Native highlights use a separate versioned SQLite store; annotation JSON transfers preserve unsupported records without rendering or silently dropping them. Notebook work is deferred.
- Page mutations must keep annotations, snippets, current-page state, and the saved PDF synchronized.

## AI integration

AI explanations currently use a locally installed Codex CLI from the desktop app; this is a preview boundary, not the final provider architecture.

Preserve the current safety properties when changing it: Codex prompts go through stdin, temporary files are cleaned up, requests can be cancelled, execution has a timeout, structured output is validated, and Codex runs with the restricted non-interactive arguments defined in `crates/cinnabar-core/src/ai/protocol.rs`. Request execution and cleanup live in `crates/cinnabar-core/src/ai/runner.rs` and `crates/cinnabar-core/src/ai/workspace.rs`. The native assistant sends the active page image and bounded text context through this runner; chats are temporary. Mock CLI tests establish execution and cancellation behavior, not live provider verification.

## Verification

Run `bun run check` for formatting, typed ESLint, TypeScript, Knip, and Bun tests. Generate bindings first on a fresh checkout with `bun run generate:bindings`. Use `bun run check:rust` for Rust formatting, Clippy, and tests, and `bun run audit:rust` for the dependency policy.

ESLint's existing findings are tracked per file/rule in `eslint-suppressions.json`. Fix findings and use `bun run lint:prune` to reduce that baseline; preserve enforcement for new code. Knip uses the notebook package's declared exports as entry points. Keep generated bindings and build output out of formatting and linting. See `DEVELOPMENT.md` for maintenance commands, hook behavior, and audit exceptions.

Run checks proportional to the change:

- Native workspace: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`; see `DEVELOPMENT.md` for PDFium and isolated library setup.
- TypeScript or React: `bunx tsc --noEmit`, relevant `bun test` coverage, `bun run build:frontend`.
- Rust or native commands: Cargo tests, formatting, Clippy, plus the frontend checks because bindings may change.
- Desktop workflows: `bun run dev` or `bun run build -- --no-bundle` when practical.
- Every change: `git diff --check`.

For file workflows, verify the native desktop path. Browser automation may test frontend behavior with mocked native calls, but does not establish desktop workflow coverage. For PDF rendering or annotations, exercise a multi-page document and confirm cancellation/cleanup paths, persistence, page changes, and export behavior affected by the change.

## Repository hygiene

Preserve unrelated working-tree changes. Keep edits scoped, use `apply_patch` for source changes, and avoid destructive Git commands. Do not commit generated bindings, build output, or user-owned files unless explicitly requested.

## Graphify

Graphify is an optional, agent-neutral codebase navigation tool. Any AI agent can use its CLI when `graphify-out/graph.json` exists.

For a codebase or architecture question, start with one of these commands from the repository root:

```sh
graphify query "<question>"    # focused subgraph
graphify path "<A>" "<B>"     # relationship path
graphify explain "<concept>"   # focused node context
```

Use Graphify to orient before opening many source files. Then read and modify the specific files needed for the task. If Graphify is unavailable or its graph is stale, use normal repository inspection and say so.

After code changes, refresh the local graph with `graphify update .`. Graphify output is local and ignored by Git, so agents must not treat its absence as a repository error.
