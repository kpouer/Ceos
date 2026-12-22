# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What is Ceos

Ceos is a desktop log viewer written in Rust using [egui](https://crates.io/crates/egui)/[eframe](https://crates.io/crates/eframe). It is designed to open large log files (several GB) and manipulate them with filtering commands similar to `grep` and `cut`.

## Commands

```bash
# Build and run
cargo build
cargo run

# Run all tests
cargo test

# Run tests for a specific crate
cargo test -p buffer-core
cargo test -p search

# Run a single test by name
cargo test test_name

# Lint
cargo clippy

# Benchmarks
cargo bench
```

## Workspace structure

This is a Cargo workspace. The main binary crate is at the root; library crates live under `crates/`:

- **`crates/buffer-core`** — core data types: `Line`, `LineGroup`, `Position`, `TextRange`, `CaretState`. No egui dependency.
- **`crates/search`** — `SearchMatcher` trait + implementations (case-sensitive, case-insensitive, regex).
- **`crates/syntax`** — syntax tokenizer built on `logos`.
- **`crates/highlight`** — `Highlight` model and `HighlightManager`; depends on egui for colors.
- **`crates/tools`** — small utilities: `AppLogger`, `TextTool`, `RangeTools`, `MiscTool`.

## Architecture

### Entry point and top-level app

`src/main.rs` initialises `AppLogger` and calls `eframe::run_native` with a default `Ceos` struct.

`src/ceos/mod.rs` contains the `Ceos` struct, which implements `eframe::App`. It owns all major subsystems and drives the per-frame UI. On each frame it drains an `mpsc` channel of `Event` values, then builds the menu bar, panels, and central `TextPane`.

### Event bus

All inter-component communication uses a single `std::sync::mpsc` channel carrying `Event` values (`src/event.rs`). Most structs receive a `Sender<Event>` clone at construction time. Background threads (file loading, action execution) communicate back to the main thread exclusively through this channel.

### Buffer

`src/ceos/buffer/buffer.rs` holds the file content as a `Vec<LineGroup>`. Lines are batched into groups of `DEFAULT_GROUP_SIZE` (1000). Each `LineGroup` can be compressed with lz4 (`crates/buffer-core/src/line_group.rs`) to reduce memory for large files — only the group currently being accessed stays decompressed. The compression toggle is controlled by `Options` and persisted in `ceos.toml`.

File loading runs in a background thread via `BufferLoader` and sends `BufferLoadingStarted` / `BufferLoading` / `BufferLoaded` events back to the main thread.

### Commands

There are two kinds of commands, both entered in the command bar at the bottom of the window:

1. **Filter commands** (live, non-destructive view): `LineFilter` (`filter <term>&<term>`), `ColumnFilter`, `LineDrop`. These implement the `Command` trait (`Action + Renderer + Display`). While typed, `CommandManager::try_filter_command` parses them and stores the active command. The `Renderer` side draws the filtered view over the text pane. Pressing Enter calls `CommandManager::execute`, which runs the action in a background thread and swaps in the resulting buffer.

2. **Direct commands** (execute immediately): Parsed via `Event::try_from(&str)` — e.g. `:42` for goto-line, `zoom <size>`, `highlight <term> [i]`, `close`, `?` for help.

`CommandManager` (`src/ceos/command_manager.rs`) owns the command buffer string, the current filter command, and an `action_in_flight` flag that prevents overlapping long-running actions.

### TextPane and rendering

`src/ceos/gui/textpane/` is the main editing widget. It is composed of:
- `Gutter` — line numbers on the left
- `TextArea` — the scrollable text content

Rendering is modular: `RendererManager` (`renderer/renderer_manager.rs`) holds a stack of `Renderer` trait objects. The active filter command also implements `Renderer` to control which lines are painted and how. Additional renderers handle the caret, selection, and text.

### Keyboard shortcuts

`shortcuts.toml` (read from the working directory at startup) maps key-combo strings to `Action` enum variants. `KeyboardHandler` parses this file; on failure it falls back to hardcoded defaults. `Action::execute` dispatches on `ActionContext` which holds a mutable reference to `TextAreaProperties`.

### Configuration

`ceos.toml` in the current working directory stores `Options` (currently: `compression: bool`). It is loaded at startup and saved whenever options change.

## Linting

The workspace enforces `clippy::unwrap_used = "deny"`. Use `.expect("reason")` or proper error propagation instead of `.unwrap()`.
