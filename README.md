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

`-t` matches an open task by its full name or by any part of it that fits only one task, ignoring case. Sessions are logged under the task's full name, and each completed work session adds one to its count. If several tasks match, pomo lists them and doesn't start. A name that matches no task still works as a free-form label, without task credit.

### Stats and history

```sh
pomo stats                  # today, last 7 days, all time, streaks, records, time of day
pomo stats -t docs          # one task, matched the same way as the timer's -t
pomo history                # last 20 sessions
```

Unreadable rows in `history.csv` are skipped with a warning. Colours are off when output isn't a terminal or `NO_COLOR` is set.

### Taskbar progress

In Windows Terminal, the taskbar icon shows the timer's progress, turning yellow while paused. Set `POMO_TASKBAR=0` to turn it off, or `POMO_TASKBAR=1` to turn it on in another terminal that supports the `OSC 9;4` progress sequence.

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
