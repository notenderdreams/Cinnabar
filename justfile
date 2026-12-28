default: run

install:
    bun install
    cargo fetch --manifest-path src-tauri/Cargo.toml

run:
    bun run dev

run-native:
    cargo run -p cinnabar-desktop

run-frontend:
    bun run dev:frontend

build:
    bun run build

build-frontend:
    bun run build:frontend

check:
    bun run check
    bun run check:rust

check-native:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo test --workspace

format:
    bun run format
    cargo fmt --manifest-path src-tauri/Cargo.toml

audit:
    bun run audit:rust

clean:
    cargo clean --manifest-path src-tauri/Cargo.toml
    rm -rf dist node_modules
