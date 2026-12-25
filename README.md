# gemini-tui

A fast, native Rust terminal AI interface inspired by **Gemini**'s calm gradient aesthetic and **opencode**'s centered keyboard-first layout. Redesigned using WCAG 2.2 AA contrast targets, responsive reflow, reduced-motion support, and native multi-tab sessions.

## Build & Run

```sh
cd /home/potato47/gemini-tui
cargo build --release --offline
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
- Run `/key YOUR_GEMINI_API_KEY` inside the TUI (input is masked, saved to `~/.config/gemini-tui/config.json` with `0600` permissions, and passed to `curl` over stdin so it never appears in `ps`).

Without an API key, `gemini-tui` opens immediately in **demo preview** mode.

## Tabs & Shortcuts

- `Ctrl+T` (or click `+`) — open a new session tab
- `Ctrl+X` (or click `×`) — close tab (streams stop cleanly)
- `Ctrl+Z` — restore last closed non-empty tab
- `Ctrl+Tab` / `Alt+Left` / `Alt+Right` / `Alt+1..9` (or click tab) — switch tabs
- Background tabs show a streaming indicator and `•` unread badge when finished
- `Ctrl+K` — Gemini model picker · `Ctrl+G` — jump to latest · `Ctrl+L` — clear · `Esc` — stop stream · `Ctrl+C` — quit

## Commands

| Command | Action |
|---|---|
| `/tab [new\|close\|restore\|rename <name>]` | Manage tabs |
| `/close` | Close current tab |
| `/model` | Interactive Gemini model picker (`Ctrl+K`) |
| `/theme` | Cycle `Gemini Dark`, `Aurora`, `Midnight OLED`, `Gemini Light` |
| `/motion` | Toggle reduced motion (also reads `REDUCED_MOTION=1`) |
| `/key <api_key>` | Save Gemini API key (`0600`) and switch to live mode |
| `/system <prompt>` | Set or clear system instruction |
| `/new` | Reset current tab conversation |
| `/clear` | Clear visible messages (`Ctrl+L`) |
| `/demo` | Toggle demo preview mode |
| `/export` | Save active tab chat to `/tmp/gemini-tui-chat.md` |
| `/help` | Show commands and keybindings |
| `/quit` | Exit cleanly (`Ctrl+C`) |

## Verification flags

- `--bench`: headless startup-to-first-frame timing
- `--preview`: multi-tab chat frame (`100×30`)
- `--preview-hero`: empty hero state (`100×30`)
- `--preview-narrow`: narrow terminal reflow (`56×20`)
