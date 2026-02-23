# ⚡ QuickSetup (`qs`)

> A personal developer file vault with an interactive TUI — store, organize, and import reusable files across projects.

Built with Rust, [ratatui](https://docs.rs/ratatui/latest/ratatui/) and [crossterm](https://docs.rs/crossterm/).

---

## Quick Start

### Prerequisites

- [Rust toolchain](https://rustup.rs/) (1.85+)

### Clone & Install

```bash
git clone https://github.com/<your-username>/quicksetup.git
cd quicksetup
cargo install --path .
```

This installs the `qs` binary globally — it works from **any directory** on your machine.

### Verify

```bash
qs --help
```

---

## Usage

### Store files into your vault

```bash
# Store a config file
qs add .editorconfig --name ".editorconfig" --category configs --tags "editor,formatting"

# Store a credentials file (hidden in previews)
qs add gcp-key.json --name "GCP Key" --category credentials --sensitive

# Store a directory
qs add .agents/skills/my-skill --category agentskills

# Custom import target path
qs add ci.yml --name "Rust CI" --category ci --target ".github/workflows/ci.yml"
```

> **Auto-gitignore:** When you `qs add` from inside a Git repo, the source file is automatically added to that repo's `.gitignore`.

### Import files into a project

```bash
cd ~/new-project

# Import by name
qs import ".editorconfig"

# Force overwrite if it already exists
qs import "GCP Key" --force
```

### Launch the TUI

```bash
qs
```

Interactive vault browser with categories, fuzzy search, multi-select, and preview.

### Other commands

```bash
qs list                          # List everything in the vault
qs list --category configs       # Filter by category
qs search "editor"               # Fuzzy search
qs preview ".editorconfig"       # Preview file contents
qs remove "old-item"             # Delete from vault
```

---

## TUI Keybindings

| Key | Action |
|---|---|
| `↑`/`k`, `↓`/`j` | Navigate up/down |
| `←`/`h`, `→`/`l` | Navigate left/right |
| `Tab` | Switch panel (categories ↔ items) |
| `Space` | Toggle item selection |
| `Enter` | Import selected items into CWD |
| `/` | Start fuzzy search |
| `Esc` | Cancel search |
| `x` | Clear search |
| `p` | Toggle preview panel |
| `d` | Delete highlighted item |
| `?` | Help overlay |
| `q` / `Ctrl-C` | Quit |

---

## Vault Storage

All items are stored locally at `~/.quicksetup/`:

```
~/.quicksetup/
├── manifest.json         # Index of all vault items
└── vault/
    ├── configs/           # Category folders
    ├── credentials/
    ├── agentskills/
    └── templates/
```

The manifest tracks metadata (name, category, tags, target path, timestamps, sensitivity flags) for each item.

---

## CLI Reference

| Command | Description |
|---|---|
| `qs` | Launch interactive TUI |
| `qs add <path>` | Store file/dir into vault |
| `qs import <name>` | Import item into current directory |
| `qs list` | List vault contents |
| `qs search <query>` | Fuzzy search items |
| `qs preview <name>` | Preview item contents |
| `qs remove <name>` | Remove item from vault |

### `qs add` options

| Flag | Description |
|---|---|
| `--name`, `-n` | Display name (defaults to filename) |
| `--category`, `-c` | Category folder (default: `general`) |
| `--tags`, `-t` | Comma-separated tags |
| `--description`, `-d` | Description text |
| `--target` | Relative path when imported |
| `--sensitive`, `-s` | Mark as sensitive (hides preview) |

### `qs list` options

| Flag | Description |
|---|---|
| `--category`, `-c` | Filter by category |
| `--tag`, `-t` | Filter by tag |

### `qs import` options

| Flag | Description |
|---|---|
| `--force`, `-f` | Overwrite existing files |

---

## Use Cases

| Scenario | Example |
|---|---|
| Agent / AI configs | `.agents/skills/SKILL.md`, `.cursorrules` |
| Credentials | GCP service keys, AWS credential templates |
| Editor configs | `.editorconfig`, `.prettierrc`, `rustfmt.toml` |
| CI/CD pipelines | `.github/workflows/ci.yml`, `.gitlab-ci.yml` |
| Docker scaffolding | `Dockerfile`, `docker-compose.yml` |
| Git config | `.gitignore` templates, `.gitattributes` |
| Project templates | `README.md`, `CONTRIBUTING.md`, `LICENSE` |

---

## Development

```bash
# Run in development mode
cargo run

# Run with a subcommand
cargo run -- list
cargo run -- add ./some-file --category configs

# Build release binary
cargo build --release
```

---

## License

MIT
