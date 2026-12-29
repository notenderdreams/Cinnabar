# Development & Contributing Guide

This document covers local setup, tooling, architecture, and contribution guidelines for **Cinnabar**.

---

## Tech Stack

- **Native desktop port**: Rust, [GPUI](https://www.gpui.rs/), PDFKit on macOS, and PDFium on Windows/Linux.
- **Existing desktop application**: [Tauri v2](https://tauri.app), React 19, TypeScript, [Vite](https://vitejs.dev), and [Tailwind CSS v4](https://tailwindcss.com).
- **Tauri runtime & package manager**: [Bun](https://bun.sh).
- **Tauri PDF engine & rendering**: [PDF.js](https://mozilla.github.io/pdf.js/) and [pdf-lib](https://pdf-lib.js.org/).
- **Math & Markdown Rendering**: [KaTeX](https://katex.org/), `react-markdown`, `remark-math`, `rehype-katex`
- **Icons**: [Lucide React](https://lucide.dev)

---

## Prerequisites

Before getting started, make sure you have installed:

1. **Bun** (v1.1+):
   ```bash
   curl -fsSL https://bun.sh/install | bash
   ```
2. **Rust & Cargo** (stable):
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
3. **Platform Build Tools**:
   - **macOS**: Xcode Command Line Tools (`xcode-select --install`)
   - **Linux**: Standard Tauri dependencies (`webkit2gtk`, `libssl-dev`, etc.)
   - **Windows**: Microsoft Visual Studio C++ Build Tools & WebView2

---

## Native GPUI workspace

The root Cargo workspace contains `cinnabar-desktop` (the GPUI application), `cinnabar-pdf` (native PDF backends), and `cinnabar-core` (shared library and AI logic). It excludes `src-tauri`, which remains a separate Cargo project. Install a Rust toolchain that supports edition 2024 and the platform build tools required by GPUI.

The workspace defaults to the native GPUI app. From the repository root:

```bash
cargo run
cargo run -- "/path/to/document.pdf"
cargo run -- --help
cargo build --release -p cinnabar-desktop
```

The Cargo config uses mold on Linux when `ld.mold` is on `PATH`, and on macOS when `ld64.mold` is on `PATH`. This requires mold 3.1 or later on macOS. Both platforms fall back to the system linker if the matching command is missing. Windows uses Cargo's default linker. The dev profile disables debug information and incremental compilation to keep build artifacts smaller.

On macOS, install the Xcode command-line tools. If another toolchain has set `LIBCLANG_PATH`, try `env -u LIBCLANG_PATH cargo run` so GPUI can discover Apple's libclang. If discovery still fails, use `LIBCLANG_PATH="$(xcode-select -p)/usr/lib" cargo run`.

The native workspace's release profile enables thin LTO, a single code-generation unit, and symbol stripping. Its standalone executable is `target/release/cinnabar-desktop` (`.exe` on Windows); this is not an application bundle or installer.

macOS uses system PDFKit for the reader. Windows and Linux require a compatible external PDFium shared library: set `PDFIUM_LIBRARY_PATH` to its full path, place it beside the executable, or make it available through the system library loader. PDFium is not bundled by these commands. The ignored PDFium-specific tests also require the runtime on macOS.

The native library stores `library.sqlite3` under the platform data directory in `com.cinnabar.desktop`, matching the existing Tauri library location. Set `CINNABAR_DATA_DIR` to a separate directory to isolate development or smoke tests from your real library; the override is the directory containing the database, not the database filename. The library database is shared, but Tauri webview localStorage and IndexedDB are not automatically migrated.

The port is staged, not feature-parity: it opens and reopens PDFs and restores reading position. Native text highlights, area highlights, freehand highlights, and pen strokes persist in `native-annotations.sqlite3`, separate from the legacy library and webview stores. Document identity includes the canonical path and PDF content; changed or moved PDFs do not silently inherit another revision's annotations. Use File → Import/Export Annotations to transfer annotation JSON. Unsupported annotation types and metadata survive JSON round-trips, but are not rendered or editable in the native reader.

Save PDF (Cmd/Ctrl+S) opens a native save-as dialog and writes an incremental copy with vector highlights and round-capped drawing strokes. The source is never overwritten; existing PDF bytes, pages, text, and embedded annotations remain intact. Crop boxes and page rotation are respected. Annotations are flattened into page content, matching the existing export workflow. Signed/encrypted PDFs, externally changed sources, and unsupported imported annotation types are refused rather than silently losing data. Reading filters affect display only, not exported PDF colors.

Native reader preferences persist atomically in `native-settings.json`: app theme, sidebar/assistant visibility, zoom, highlight color, and PDF reading filters. The existing Display Filters button provides the six reading themes plus brightness, contrast, and grayscale controls. Unknown preference fields are preserved, and corrupt or newer-version files are not overwritten. The annotation toolbar supports Pointer (`V`), Line Highlight (`L`), Freehand Highlighter (`H`), filled Area Box (`R`), Pen (`P`), and Eraser (`E`). Area boxes and drawing strokes use normalized page coordinates, persist as React-compatible annotation records, and participate in annotation JSON and PDF exports. Freehand Highlighter uses a 7.5pt translucent stroke; Pen uses a 3pt opaque stroke, both with the selected color and round caps/joins. Live drawing previews use GPU paths without rebuilding page bitmaps on mouse movement; queued saves keep pending strokes visible. Eraser removes whole native-rendered annotations using a 22px display-space brush plus stroke-width tolerance, matching the React eraser. Dragged eraser paths include the space between mouse events; hits disappear immediately and deletions persist atomically on release. Unsupported imported records are never erased. Cancelling an eraser drag restores its uncommitted removals; failed saves restore the stored annotations. A completed box returns to Pointer, while freehand tools and Eraser stay selected. Escape, tool changes, zoom changes, space-panning, and window deactivation cancel the active drag. Stroke size/opacity controls, area outlines, underline styles, the remaining annotation tools, configurable shortcuts, provider settings UI, and release packaging remain unfinished. Notebook editing is explicitly deferred.

Snip (`C`) copies a dragged page region as a PNG image to the native clipboard and returns to Pointer. It captures the current rendered resolution, reading filters, highlights, and drawing strokes, including pending saves, without the selection outline or application chrome. Regions must exceed 6 display pixels in both dimensions; Escape and the existing drag-cancellation paths leave the clipboard unchanged. Snip does not create an annotation, save a snippet, or send anything to AI.

Explain Region (`A`) opens a compact prompt next to the cursor after a drag or click. Suggestion chips fill the draft without sending it. Replies expand upward above the composer, and follow-ups use the same captured region and up to three recent exchanges. The crop is not displayed. Nothing is sent until you press Send or Cmd/Ctrl+Enter; Escape closes the prompt and cancels any active request. Crops are capped at a 1600px edge, surrounding page text at 12,000 characters, and questions at 8,000 characters. Document text is explicitly treated as untrusted context. Explanations are temporary, independent of the assistant chat, and are not saved as annotations or included in exports.

The native assistant uses a locally installed, authenticated Codex CLI. It sends an image and bounded text from the active page, includes recent conversation context, and displays Markdown replies. Suggested prompts, the send/cancel button, and new chat are wired; chat sessions are temporary, and attachments and notebook actions are not implemented. Mock CLI tests verify stdin, restricted arguments, cancellation, and temporary-file cleanup; a live provider request has not been verified. Test native workflows with an isolated data directory and avoid live AI requests unless deliberately authorized.

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# With an external PDFium runtime, also run its ignored tests:
PDFIUM_LIBRARY_PATH="/path/to/pdfium-library" cargo test -p cinnabar-pdf -- --ignored
```

These checks do not replace manual testing on each desktop platform. Native release packaging and full application parity remain work in progress.

The toolbar input regression runs with `cargo test -p cinnabar-desktop toolbar_clicks_select_tools`. It uses a simulated GPUI window to check tool clicks, stale pan recovery, and background, middle-button, and Space panning. Like the other native PDF tests, it requires PDFium and is ignored by default outside macOS. GPUI's dev-only `test-support` feature currently pulls in `git2` 0.20.4, adding three soundness advisories to the existing native dependency-policy failures; it is not part of normal application builds.

---

## Existing Tauri application

### 1. Install Dependencies

Always use Bun for dependency management:

```bash
bun install
```

### 2. Run the Desktop Application

Launches the Tauri v2 desktop application with hot module reloading (HMR):

```bash
bun run dev
```

### 3. Run the Frontend Dev Server for Tauri

Runs the frontend server used by Tauri. This is not a supported standalone browser app:

```bash
bun run dev:frontend
```

---

## Testing & Quality Checks

The maintenance tools are installed by `bun install`, which also activates the shared Husky hook. Use the pinned Bun version in `package.json`. On a fresh checkout, run `bun run generate:bindings` before checks that need native types.

| Command                | Purpose                                                                 |
| ---------------------- | ----------------------------------------------------------------------- |
| `bun run format`       | Format supported files and sort Tailwind classes using `src/index.css`. |
| `bun run format:check` | Check formatting without modifying files.                               |
| `bun run lint`         | Run typed ESLint, React Hooks, accessibility, and React Refresh checks. |
| `bun run lint:fix`     | Apply safe ESLint fixes.                                                |
| `bun run lint:prune`   | Remove resolved findings from the lint baseline.                        |
| `bun run typecheck`    | Check application and imported notebook TypeScript.                     |
| `bun run knip`         | Find unused files, exports, and dependencies across both workspaces.    |
| `bun run check`        | Run the complete frontend maintenance suite.                            |
| `bun run check:rust`   | Check Rust formatting, run Clippy, and run Rust tests.                  |
| `bun run audit:rust`   | Check Rust dependency advisories, licenses, sources, and bans.          |

Prettier owns formatting; ESLint's conflicting formatting rules are disabled. Generated bindings, build artifacts, and local research output are excluded. Knip discovers Vite entry points and the notebook package's exported entry points, with Bun tests included explicitly.

`eslint-suppressions.json` records existing findings by file and rule. New files and increases in those counts fail linting. This allows gradual cleanup without disabling correctness rules across the project. Fix the underlying finding, run `bun run lint:prune`, and include the reduced baseline in the same commit. Regenerating the baseline to accept new violations defeats that check.

The pre-commit hook runs lint-staged: ESLint and Prettier on staged JS/TS, Prettier on staged documents/styles/configuration, and rustfmt checks when Rust files are staged. Full-project checks run in CI on macOS, Windows, and Linux. Keep commit hooks quick; run `bun run check` and the relevant native checks before opening a PR.

Install the audit CLI once with `cargo install cargo-deny --version 0.20.2 --locked`. `deny.toml` checks desktop targets and records explicit exceptions for unmaintained transitive GTK/Tauri/dialog dependencies. It also documents the remaining Linux `glib` advisory, whose fixed version is incompatible with Tauri's GTK 3 dependency tree. Review these exceptions during native dependency upgrades. Other vulnerability/soundness advisories and yanked releases fail the audit; dependency updates must pass native tests, Clippy, and frontend checks.

The GitHub Actions workflow runs checks on pull requests and pushes to `main`. It also runs the Rust dependency policy in a separate job. Local successful checks do not replace verification on the other desktop platforms.

Run the verification suite before committing changes:

```bash
# Run frontend test suite
bun test

# Run Rust unit tests
cargo test --manifest-path src-tauri/Cargo.toml

# Check Rust formatting and common mistakes
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# Type check
bunx tsc --noEmit

# Production frontend build
bun run build:frontend

# Check formatting/whitespace
git diff --check
```

---

## Building Binaries

### Frontend Assets for Tauri

```bash
bun run build:frontend
```

### Tauri Desktop Application

```bash
bun run build
```

The compiled platform-native installer/executable will be placed in `src-tauri/target/release/bundle/`.

---

## Architecture Overview

```
├── src/
│   ├── components/       # UI grouped by viewer, annotations, dashboard, layout, modals, settings, AI
│   ├── hooks/            # PDF loading, sessions, page mutations, annotations, search, AI
│   ├── lib/              # Domain implementations, types, constants, generated bindings
│   │   ├── ai/           # Prompts, response formatting, drag state, region context
│   │   ├── annotations/  # Selection, annotation transfer, presentation, rasterization
│   │   ├── pdf/          # PDF.js worker, page processing, export, viewer geometry
│   │   ├── storage/      # Existing localStorage and IndexedDB persistence formats
│   │   ├── snippets/     # Snippet capture and stitching
│   │   ├── media/        # Image geometry and processing helpers
│   │   └── theme/        # Reading theme behavior
│   ├── utils/tauriBridge.ts # Public desktop interface
│   ├── utils/tauri/      # Capability modules with native calls
│   ├── App.tsx           # Main application entry
│   └── index.css         # Design system tokens and styles
├── crates/
│   ├── cinnabar-desktop/ # GPUI workspace, library, and reader
│   ├── cinnabar-pdf/     # PDFKit and PDFium backends
│   └── cinnabar-core/    # Shared AI and library modules
├── src-tauri/
│   ├── src/app.rs        # Tauri setup and binding generation
│   ├── src/app/menu.rs   # Native menu definitions
│   ├── src/commands/     # Tauri command adapters and their single registration point
│   ├── src/documents/    # File IO, scan limits, document data types
│   ├── src/pdf/          # PDF mutations and fingerprinting
│   ├── src/media.rs      # Image compression and encoding
│   ├── src/platform.rs  # Shared desktop environment helpers
│   ├── src/shortcuts/    # Shortcut definitions and dispatch
│   ├── src/lib.rs        # Small native library entry point
│   ├── capabilities/     # Tauri 2 security permissions & capabilities
│   └── Cargo.toml        # Rust dependencies
├── assets/               # Media & preview assets
└── tests/                # Unit and integration tests (bun:test)
```

### Native Tauri Bridge

In the Tauri frontend, desktop-specific operations (file dialogs, folder scanning, file reading/writing, clipboard access, external URL opening) must route through [`src/utils/tauriBridge.ts`](src/utils/tauriBridge.ts). Use native file dialogs, clipboard access, window operations, and URL opening. The GPUI application uses Rust modules directly and does not use this bridge.

The bridge re-exports capability modules in `src/utils/tauri/`. UI and domain callers use the public bridge; capability modules share native result handling without importing the public bridge back into themselves. Domain types live in `src/lib/types/`; avoid adding compatibility re-exports in unrelated folders.

Native commands are registered once in [`src-tauri/src/commands/mod.rs`](src-tauri/src/commands/mod.rs). Specta generates their TypeScript interface at `src/lib/bindings.ts`. The generated file is ignored by Git and refreshed automatically by `bun run dev:frontend` and `bun run build:frontend`. Run it directly when needed:

```bash
bun run generate:bindings
```

Keep command failures serializable at the Tauri boundary. Use `anyhow` with context inside Rust modules, then convert unexpected failures to a frontend-safe message. Expected outcomes such as closing a dialog or cancelling an AI request should remain normal return values.

Native domain modules own processing and persistence; command adapters own Tauri arguments, dialogs, and serialized results. Tests for native implementations sit alongside their domain modules. `useDocumentSession` owns opening and resuming documents, while `usePdfPageMutations` coordinates PDF persistence, reload, annotation/snippet reindexing, and navigation.

Cinnabar currently targets desktop platforms only. Do not add mobile-specific entry points or configuration unless mobile support becomes an explicit project goal.

---

## Contribution Guidelines

1. **Keep it focused**: Scope PRs to single features, bug fixes, or performance improvements.
2. **Follow the design system**: Adhere to the design tokens and visual guidelines in `src/index.css`.
3. **Test desktop workflows**: Verify native file dialogs, saves, clipboard operations, and window behavior. Mock native calls in frontend tests.
4. **Preserve formatting & types**: Keep TypeScript strict and ensure `bun test` and `cargo test` pass.
