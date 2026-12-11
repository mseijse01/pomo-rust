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

New to pomo? `pomo guide` prints a short walkthrough, and the first run shows a welcome.

A **pomodoro** is 25 minutes of focus on one task, followed by a 5-minute break. Every 4th pomodoro is followed by a 15-minute long break.

```sh
pomo add "Answer emails" -e 1   # add a task, estimated at 1 pomodoro (optional)
pomo                            # pick one of your open tasks, then the timer starts
pomo emails                     # start straight on a task, by name or part of it
pomo 3                          # ... or by its number
pomo -w 50 -s 10 -l 20 -e 3     # custom work / short break / long break / interval
pomo -n desktop                 # notifications: both (default), sound, desktop, none
```

Breaks and the next pomodoro wait for you to press space. If you start pomo again within 30 minutes, it continues your set (e.g. at pomodoro 3/4).

### Keys

| Key | Action |
| --- | --- |
| `space` / `p` / `enter` | Pause, resume, or start the queued break or pomodoro |
| `d` | Task done: mark it done and start the break now |
| `t` | Pick the task for the next pomodoro |
| `1` / `5` / `0` | Add 1 / 5 / 10 minutes |
| `b` / `w` | Skip to the break / back to work |
| `r` | Restart the current timer |
| `v` | Toggle big digits / progress bar |
| `m` | Mute sounds |
| `q` / `esc` / `ctrl+c` | Quit |

**One task per pomodoro.** The task can change between pomodoros (during a break or before work starts), or be set on a pomodoro that has none yet.

**Finishing early is a win.** `d` past the halfway mark counts as a full pomodoro, for the task and toward the long break. Skipping (`b`/`w`) or quitting logs the time you spent but doesn't count as a pomodoro.

### Tasks

```sh
pomo add "Write docs" -e 4   # with an estimate of 4 pomodoros
pomo tasks                   # your list: number, status, pomodoros done / estimated
pomo done 1
pomo remove 1
```

Tasks are matched by their full name or any part of it that fits only one open task, ignoring case. If several match, pomo lists them and doesn't start. A name that matches no task still works as a free-form label, without task credit. The older `pomo task add/list/done/remove` forms still work.

### Stats and history

```sh
pomo stats            # today, last 7 days, all time, streaks, tasks done, records
pomo stats -t docs    # one task, matched the same way as above
pomo history          # last 20 entries
```

Both print where the history file lives. Unreadable rows in `history.csv` are skipped with a warning, and a file with unknown columns (e.g. from another tool) is reported and left untouched. Colours are off when output isn't a terminal or `NO_COLOR` is set.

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
