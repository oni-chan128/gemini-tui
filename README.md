# gemini-tui

A fast, native Rust terminal AI interface inspired by **Gemini**'s clean gradient aesthetic and **opencode**'s centered, borderless terminal layout.

## Build & Run

```sh
cd /home/potato47/gemini-tui
cargo build --release
./target/release/gemini-tui
```

Optional: symlink it into your `PATH`:

```sh
ln -sf /home/potato47/gemini-tui/target/release/gemini-tui ~/.local/bin/gemini-tui
```

## Launching via `agy`

In `~/.bashrc`, bare `agy` launches `gemini-tui`, while `agy-real` and `agy <args>` pass straight through to `/home/potato47/.local/bin/agy`.

## Connecting to Gemini

- Export `GEMINI_API_KEY` (or `GOOGLE_API_KEY`) before launching, **or**
- Run `/key YOUR_GEMINI_API_KEY` inside the TUI (input is masked and saved to `~/.config/gemini-tui/config.json` with `0600` permissions; sent to `curl` over stdin so it never appears in `ps`).

Without an API key, `gemini-tui` opens immediately in **demo preview** mode so you can test streaming, markdown rendering, themes, and slash commands.

## Commands

| Command | Action |
|---|---|
| `/model` | Interactive Gemini model picker (`Ctrl+K`) |
| `/theme` | Cycle `Gemini Dark`, `Aurora`, `Midnight OLED`, `Gemini Light` |
| `/key <api_key>` | Save Gemini API key (`0600`) and switch to live mode |
| `/system <prompt>` | Set or clear system instruction |
| `/new` | Start a fresh session and reset token count |
| `/clear` | Clear visible messages (`Ctrl+L`) |
| `/demo` | Toggle demo preview mode |
| `/export` | Save conversation to `/tmp/gemini-tui-chat.md` |
| `/help` | Show commands and keybindings |
| `/quit` | Exit cleanly (`Ctrl+C`) |

## Benchmarks

- `--bench`: headless startup-to-first-frame timing
- `--preview`: print a rendered chat frame to stdout
