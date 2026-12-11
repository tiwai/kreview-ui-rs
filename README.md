# kreview-ui (Rust Version)

A high-performance Terminal UI (TUI) program written in Rust for displaying and triaging code review results of downstream Linux kernel commits. This project is a complete, compiled, warning-free port of the original Python reference implementation, built with `ratatui` and `crossterm`.

---

## Features

- **Interactive Grid Navigation:** Move row-by-row and column-by-column to select a specific commit or AI model review.
- **Rich Summary Highlighting:** Parses custom formatting tags (`@KEY[n]@`, `@BOLD_START@`) to render high-contrast summary sections, bold badges, and cyan shortcut hints.
- **Standard Git Diff Highlighting:** Complete color-coded rendering of code additions (Green), deletions (Red), hunk boundaries (Cyan), and metadata/index headers (Magenta).
- **Inline Review Highlighting:** Parses and styles quoted code segments starting with `>` inside review text blocks, preserving exact indentation, multiple spaces, and 8-character Linux kernel tab-alignments.
- **Persistent Status Tracking:** Toggle status (`⚪ Unread` → `✅ OK` → `❌ Bad`) with persistent marker files stored securely. Existing notes inside status marker files are safely preserved.
- **Commit Notes:** Write, edit, and view multi-line note texts for any commit. Notes are stored under a configurable notes directory (defaulting to `~/.local/kreview-ui/notes`) and are displayed prominently at the beginning of the commit view.
- **Fixed Issues:** Issues already fixed later in the same branch (DB schema v2) are shown as a green `F<n>` marker; the cell count, severity filter and highlighting use open issues (found − fixed).
- **Diff View:** Compare downstream and upstream commits to see code differences (commit log excluded) via the `d` key.
- **Pre-verified Issues:** View findings and backport comparison from pre-verification (`review-pre-verification.json`) via `V` or `P`.
- **Verified Results:** View findings and re-verification results (`verified-result.json`) via `v`.
- **AI Fix Patches:** View AI-generated fix patches (indicated by a green `+` next to severity in the main table, and `[patches available]` in the downstream view) by pressing the `p` key.
- **Multilayer Config Cascading:** Config values merge seamlessly: Command Line Args (`--config <path>`) > User `~/.config/kreview-ui.json` > System `/etc/kreview-ui.json` > Default values.
- **Keyboard-driven Dialog forms:**
  - `Ctrl+A` Filter by Author
  - `Ctrl+L` Filter by Severity level
  - `Ctrl+F` Search Subject text
  - `Ctrl+B` Switch Database Branch
  - `m` Toggle Model Column visibility
- **Backstack Navigation:** ESC or `q` pop you backward through your precise screen history (e.g., SUSE diff → Downstream diff → Review Table), preventing abrupt resets.
- **Help Overlay:** Toggle an interactive help overlay screen globally at any time using the `h` or `?` key.
- **Robust & Crash-proof:** Zero-panic Unicode-aware UTF-8 character boundary safe string truncation prevents panics when displaying commit subjects containing multi-byte characters.

---

## Keyboard Shortcuts

### Main Table View
| Key | Action |
|---|---|
| `Up` / `Down` / `Left` / `Right` | Move cell selector |
| `PageUp` / `PageDown` | Scroll 10 lines up / down |
| `Home` / `End` | Jump to first / last row |
| `Enter` | Open downstream commit details |
| `x` | Toggle commit status (Unread → OK → Bad) |
| `n` | Open Note Input dialog to add/edit notes for the selected commit |
| `c` | Show downstream commit details |
| `s` | Show SUSE kernel-source commit details |
| `u` | Show upstream Linux commit details |
| `d` | Show code-only diff between downstream and upstream commits |
| `V` / `P` | Show pre-verification result for selected commit and model |
| `v` | Show verified result for selected commit and model |
| `p` | Show AI fix patches for selected commit and model |
| `1` - `5` | Open review for model at column index 1-5 |
| `h` / `?` | Toggle the Help Overlay screen |
| `Ctrl+A` | Open **Author Filter** dialog |
| `Ctrl+L` | Open **Severity Filter** dialog |
| `Ctrl+F` | Open **Subject Search** dialog |
| `Ctrl+B` | Open **Branch Switch** dialog |
| `o` | Toggle **open issues only** filter |
| `m` | Open **Model Column Visibility** dialog |
| `q` | Quit application |

### Content / Diff Viewer Screen
| Key | Action |
|---|---|
| `Up` / `Down` | Scroll 1 line up / down |
| `PageUp` / `PageDown` | Scroll 15 lines up / down |
| `Home` / `End` | Jump to top / bottom of content |
| `n` | Open Note Input dialog to add/edit notes for the viewed commit |
| `c` | Switch to downstream commit details |
| `s` | Switch to SUSE kernel-source commit details |
| `u` | Switch to upstream Linux commit details |
| `d` | Switch to code-only diff between downstream and upstream commits |
| `V` / `P` | Switch to pre-verification result (when available) |
| `v` | Switch to verified result (when available) |
| `p` | Switch to AI fix patches (when viewing an individual model review if patches are available) |
| `1` - `5` | Switch to inline review for model index 1-5 |
| `h` / `?` | Toggle the Help Overlay screen |
| `Esc` / `q` | Go back (restores previous screen in history) |

---

## Database mode (`db_mode` / `--db-mode`)

- `tree` (default): legacy DB; each commit ID directory (`sha`) is a commit of the
  expanded tree (`downstream_repo`), and `suse-commit`/`distro-commit` is the
  kernel-source commit.
- `ksource`: each commit ID directory (`sha`) is a commit of kernel-source.git
  (`suse_repo`), and `tree-commit` is the expanded-tree commit (`downstream_repo`).
  `distro-commit` no longer exists.

Use `--db-mode ksource` or `"db_mode": "ksource"` in the config file for the new DB.
In both modes `%c` expands to the expanded-tree commit and `%s` to the kernel-source commit.

## Configuration (`kreview-ui.json`)

The program loads configurations automatically. An example JSON structure:

```json
{
  "db_mode": "tree",
  "database_path": "/home/tiwai/tmp/kreviews/db",
  "default_branch": "SLE12-SP3-TD",
  "downstream_repo": "/home/tiwai/kernel/suse/expand/kernel",
  "suse_repo": "/home/tiwai/kernel/suse/kernel-source",
  "upstream_repo": "/home/tiwai/git/linus",
  "theme": "ansi-light",
  "show_token_stats": true,
  "markers_dir": "/home/tiwai/.local/share/kreview-ui/markers",
  "notes_dir": "/home/tiwai/.local/kreview-ui/notes",
  "models": ["qwen3.6", "gpt-oss"],
  "severity": "low",
  "author": "Takashi Iwai",
  "subject": "ALSA",
  "commands": [
    {"key": "ctrl-r", "name": "Mail review",
     "command": "some-prog -b %b -c %c -m %m", "mode": "terminal"}
  ]
}
```

### User-defined Commands
`"commands"` binds keys to external programs (main table and viewer):
- `"key"`: `ctrl-<char>` or `alt-<char>` (Ctrl-A/L/F/B/S are reserved).
- `"command"`: run via `sh -c`. `%b` = branch, `%c` = downstream commit, `%s` = SUSE (kernel-source) commit, `%u` = upstream commit, `%m` = model, `%%` = `%`. Values are shell-quoted automatically; unavailable values expand to `''`.
- `"mode"`: `"terminal"` (default) clears the screen, runs the program on the same terminal, and restores the UI afterwards. `"window"` spawns it detached with no terminal attached, so use a command that opens its own window, e.g. `xterm -e prog ...`.
- `"name"`: optional label shown in the help screen.

In the main table the commit is the selected row and the model is the selected model column (empty on the Subject column). In the viewer they come from the displayed commit and review.

### Startup Filters
Default filters can be configured in the JSON config and overridden by CLI flags:
- `"severity"`: Filter commits by minimum severity level (`"none"`, `"low"`, `"medium"`, `"high"`). Override on CLI with `--severity <level>`.
- `"author"`: Filter commits by committer / author name substring. Override on CLI with `--author <name>`.
- `"subject"`: Filter commits by commit subject substring. Override on CLI with `--subject <text>`.
- `"open_only"`: Boolean; when `true`, show only commits that still have open issues (toggle at runtime with `o`). Override on CLI with `--open-only[=BOOL]`.

### Review Cache
Loading a big branch means parsing thousands of small JSON files, so the parsed results are cached per branch in `$XDG_CACHE_HOME/kreview-ui/` (default `~/.cache/kreview-ui/`). Each cached review is validated against the mtime and size of its files, so changes to the database (including in-place rewrites) are picked up automatically; only changed reviews are parsed again. Git author/committer lookups from `downstream_repo` are cached by commit as well (a commit unknown to the repo stays negative until the cache file is removed or `downstream_repo` changes).

The cache is safe to delete at any time. Disable it with `--no-cache` or `"no_cache": true` in the config.

### Theme Configuration
The application supports both **Light** and **Dark** color themes based on the `"theme"` key:
- If `"theme"` contains the word `"light"` (e.g., `"light"`, `"ansi-light"`), it will render with the high-contrast light theme (Soft White background with Soft Black text).
- Otherwise, it defaults to the dark theme (Soft Charcoal Black background with Soft White text).

Colors are rendered using standard 16 ANSI colors, guaranteeing absolute compatibility and accurate color/contrast mapping across all terminal emulators and configurations.

---

## Installation & Running

Ensure you have **Rust & Cargo** installed (Rust 1.70+ recommended).

```bash
# Clone or navigate into the directory
cd kreview-ui-rs

# Run in debug mode (loads global ~/.config/kreview-ui.json by default)
cargo run

# Run with custom command-line overrides
cargo run -- --branch SLE12-SP5 --database /home/tiwai/tmp/kreviews/db

# Run explicitly with a custom configuration file override
cargo run -- --config ./kreview-ui.json

# Build optimized production binary
cargo build --release

# Run release binary
./target/release/kreview-ui
```

### Non-interactive usage

Export the rendered plain text of a review, verified result, or pre-verification without starting the TUI. The commit SHA (full or abbreviated, at least 4 hex digits; must be unambiguous) and the model ID (its directory name in the database) are required.

```bash
# Save the review to ./review-<model-description>-<sha12>.txt (same name as Ctrl-S in the TUI)
kreview-ui --model gemma-4 --save-review <sha>

# Save or print the pre-verification result
kreview-ui --model gemma-4 --save-pre-verified <sha> --output -
kreview-ui --model gemma-4 --save-pre-verified <sha> --output prever.txt

# Print the re-verification result to stdout
kreview-ui --model gemma-4 --save-verified <sha> --output -

# Save to a given file
kreview-ui --model gemma-4 --save-verified <sha> --output result.txt
```

The review export includes the diff when `--downstream-repo` (or the config) is set. Exit status is 1 on errors (unknown model, missing result, bad SHA).

---

## Running Unit Tests

Execute the unit test suite covering configuration parsing, tilde path expansion, status, and severity mappings:

```bash
cargo test
```

---

## License

Developed in 2026. Free to use under the MIT License.
