# pomo

A terminal pomodoro timer with big block digits, task tracking and a stats dashboard. Single binary, no runtime dependencies. Runs on macOS, Windows and Linux.

## Install

**macOS / Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/mseijse01/pomo-rust/main/install.sh | sh
```

Installs to `~/.local/bin` (override with `POMO_INSTALL_DIR`).

**Windows (PowerShell)**

```powershell
irm https://raw.githubusercontent.com/mseijse01/pomo-rust/main/install.ps1 | iex
```

Installs to `%LOCALAPPDATA%\pomo\bin` and adds it to your user `PATH`.

**From source** (Rust 1.88+)

```sh
cargo install --git https://github.com/mseijse01/pomo-rust
```

Prebuilt binaries are also on the [releases page](https://github.com/mseijse01/pomo-rust/releases). They are not code-signed: on macOS, a binary downloaded through a browser has to be allowed under System Settings → Privacy & Security. The install script avoids this.

## Usage

```sh
pomo                          # 25 min work, 5 min short break, 15 min long break every 4th
pomo -w 50 -s 10 -l 20 -e 3   # custom work / short break / long break / interval
pomo -t "Write docs"          # link sessions to a task
pomo -n desktop               # notifications: both (default), sound, desktop, none
```

Breaks and the next work session wait for you to press space.

### Keys

| Key | Action |
| --- | --- |
| `space` / `p` / `enter` | Pause, resume, or start the queued phase |
| `1` / `5` / `0` | Add 1 / 5 / 10 minutes |
| `b` / `w` | Skip to break / skip to work |
| `r` | Restart the current timer |
| `v` | Toggle big digits / progress bar |
| `m` | Mute sounds |
| `q` / `esc` / `ctrl+c` | Quit |

Skipping or quitting mid-session logs only the time you actually spent, and doesn't count toward the long break or the task.

### Tasks

```sh
pomo task add "Write docs" -e 4   # with an estimate of 4 pomodoros
pomo task list                    # actual vs estimated pomodoros
pomo task done 1
pomo task remove 1
```

A completed work session started with `-t` adds one to that task's count. The name matches an open task exactly, or the only open task that contains it.

### Stats and history

```sh
pomo stats                  # today, last 7 days, all time, streaks, records, time of day
pomo stats -t "Write docs"  # filtered by task
pomo history                # last 20 sessions
```

## Data

History (`history.csv`) and tasks (`tasks.json`) are plain files stored locally:

| OS | Location |
| --- | --- |
| macOS | `~/Library/Application Support/pomo/` |
| Windows | `%APPDATA%\pomo\` |
| Linux | `~/.local/share/pomo/` |

Set `POMO_DATA_DIR` to use a different directory.

## Credits

The digit font and progress bar follow [cli-pomodoro](https://github.com/ClaudeDebussy/cli-pomodoro).

## License

[MIT](LICENSE)
