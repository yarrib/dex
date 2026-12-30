# Installation

Espalier is distributed as a pre-built native binary on [GitHub Releases](https://github.com/yarrib/espalier/releases).
No Python, no runtime, no toolchain required to run it.

## Install script (recommended)

The fastest way to install Espalier is with the installer script, which downloads the right binary for your platform:

```bash
curl -sSf https://raw.githubusercontent.com/yarrib/espalier/main/install.sh | sh
```

The script will:

1. Detect your OS and CPU architecture
2. Fetch the latest release from GitHub
3. Download the correct binary
4. Place it in `~/.local/bin` (or the platform default)

After install, `espal` is available globally:

```bash
espal --help
```

> **Note:** The install script supports Linux and macOS. There is no Windows binary yet. On Windows, use
> WSL, or [build from source](#build-from-source).

## Manual install

1. Go to the [latest release](https://github.com/yarrib/espalier/releases/latest)
2. Download the binary for your platform:

| Platform | Filename |
|---|---|
| Linux x86\_64 | `espal-linux-x86_64` |
| Linux aarch64 | `espal-linux-aarch64` |
| macOS Apple Silicon (macOS 11 or later) | `espal-macos-aarch64` |
| macOS Intel (10.13 or later) | `espal-macos-x86_64` |

3. Make it executable and move it onto your `PATH`:

```bash
chmod +x espal-linux-x86_64
mv espal-linux-x86_64 ~/.local/bin/espal
```

## Upgrade

Re-run the install script to upgrade to the latest release:

```bash
curl -sSf https://raw.githubusercontent.com/yarrib/espalier/main/install.sh | sh
```

Or download the new binary manually from [GitHub Releases](https://github.com/yarrib/espalier/releases).

## Uninstall

Remove the binary from wherever you placed it:

```bash
rm ~/.local/bin/espal
```

## Build from source

Requires [Rust](https://rustup.rs/) (stable).

```bash
git clone https://github.com/yarrib/espalier
cd espalier
cargo build --release
# Binary at: target/release/espal
```

Install directly:

```bash
cargo install --path crates/espal-cli
```

## Requirements

No runtime dependencies. The `espal` binary is fully self-contained.

For building from source: Rust stable toolchain (`rustup update stable`).

## Upgrading from dex

Espalier was called `dex` up to v0.8.0. Install `espal` as above, then remove the
old binary (`rm ~/.local/bin/dex`).

What keeps working without changes:

| Old name | What happens |
|---|---|
| `dex.toml`, `dex.agent-env.toml` | Used if the `espal` version doesn't exist. `espal update` renames `dex.toml` when the template has. |
| `.dex/` | Used in place. |
| `~/.config/dex/` | Each file is used until you create the same file in `~/.config/espal/`. |
| `min_dex_version` in templates and traits | Read as `min_espal_version`. |

What you need to change:

- **Scripts and CI** that call `dex`, or download a `dex-<platform>` release binary.
- **Editor MCP config:** run `espal mcp install`, then delete the old `dex` server entry.
