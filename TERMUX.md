# Running Fanger Academy on Android Termux

Fanger Academy is a Rust/Ratatui terminal application. Termux support is based on the current implementation; Android/device testing has not been performed on this development machine.

## Requirements

- A current Termux build with an accessible storage location.
- Rust and Cargo.
- SQLite support is bundled through `rusqlite`'s bundled SQLite feature.
- A terminal that supports alternate screens, resize events, ANSI colors, and preferably mouse events.

Install build packages:

```sh
pkg update
pkg upgrade
pkg install git rust clang pkg-config openssl sqlite
```

## Build and run

```sh
cd ~/fanger-learning-local
git pull
cargo run
```

For a release binary:

```sh
cargo build --release
./target/release/fanger-academy
```

## Optional Python coding assistant

The repository also includes a separate Python terminal assistant. Install and
run it with:

```sh
pkg install python
python -m venv .venv
. .venv/bin/activate
pip install -e .
python -m fanger
```

Its project-file change checks run outside the UI event loop, with a slower
polling interval to reduce load on mobile devices.

The data and configuration locations follow Rust `dirs` resolution. On Termux these normally resolve under `~/.local/share/fanger-academy`, `~/.config/fanger-academy`, and the Termux home directory.

No storage permission or `termux-storage-setup` is required for normal application operation. If you later choose to export the database or use shared Android storage, run:

```sh
termux-setup-storage
```

Do not move `academy.db` while the application is running.

## Terminal setup

Recommended:

```sh
termux-reload-settings
```

Use an ANSI/256-color or true-color capable terminal. Narrow layouts automatically activate below 70 columns. At 48 columns or less, the status line and header are condensed.

## Troubleshooting

- If Cargo cannot find a linker, install `clang` and `pkg-config`.
- If an HTTPS provider is rejected, verify the provider URL and Rust TLS support.
- If a provider key is unavailable, configure it again in AI & Models. Keys are not stored in the provider TOML file.
- If the TUI is visually clipped after rotation, rotate and let the terminal emit a resize event; relaunching also resets the layout.
- Persian text may depend on the Android terminal font and shaping support. Mixed Persian/English text should remain readable, but perfect bidirectional rendering is terminal-dependent.

## Known limitations

- Linux system-keyring behavior is not guaranteed in every Termux setup.
- Native Android target cross-compilation is separate from running through Termux and is not configured by this repository.
- Physical sizes such as 48x16, 60x20, 80x24, and 80x30 should be treated as responsive targets; real mobile rendering requires on-device verification.
