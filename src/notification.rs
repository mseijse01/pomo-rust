use crate::config::NotifyMode;

/// What just finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    WorkDone,
    BreakDone,
}

impl Event {
    fn message(self) -> (&'static str, &'static str) {
        match self {
            Event::WorkDone => ("Work Complete!", "Time for a break."),
            Event::BreakDone => ("Break Over!", "Back to work."),
        }
    }
}

/// Called when a timer phase runs out. `muted` silences sound only.
pub fn notify(mode: &NotifyMode, muted: bool, event: Event) {
    let sound = !muted && matches!(mode, NotifyMode::Both | NotifyMode::Sound);
    let desktop = matches!(mode, NotifyMode::Both | NotifyMode::Desktop);

    if sound {
        platform::play_sound(event);
        // Terminal bell as a fallback
        print!("\x07");
    }
    if desktop {
        let (title, body) = event.message();
        platform::send_desktop(title, body);
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn spawn_quietly(program: &str, args: &[&str]) {
    use std::process::{Command, Stdio};

    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Give the child no console at all. Otherwise it shares ours, and
    // PowerShell's window handling hides or minimises the user's terminal.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let child = command.spawn();
    // Reap in the background so the timer never blocks
    if let Ok(mut child) = child {
        std::thread::spawn(move || child.wait());
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{Event, spawn_quietly};

    pub fn play_sound(event: Event) {
        let file = match event {
            Event::WorkDone => "/System/Library/Sounds/Glass.aiff",
            Event::BreakDone => "/System/Library/Sounds/Ping.aiff",
        };
        spawn_quietly("afplay", &[file]);
    }

    /// `title` and `body` are fixed strings, so they need no escaping.
    pub fn send_desktop(title: &'static str, body: &'static str) {
        let script = format!(r#"display notification "{body}" with title "{title}""#);
        spawn_quietly("osascript", &["-e", &script]);
    }
}

#[cfg(windows)]
mod platform {
    use super::{Event, spawn_quietly};

    fn powershell(script: &str) {
        spawn_quietly(
            "powershell",
            &["-NoProfile", "-NonInteractive", "-Command", script],
        );
    }

    pub fn play_sound(event: Event) {
        let file = match event {
            Event::WorkDone => "tada.wav",
            Event::BreakDone => "chimes.wav",
        };
        powershell(&format!(
            r"(New-Object Media.SoundPlayer 'C:\Windows\Media\{file}').PlaySync()"
        ));
    }

    pub fn send_desktop(title: &'static str, body: &'static str) {
        let script = format!(
            r#"
        [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
        [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime] | Out-Null
        $template = @"
        <toast>
          <visual>
            <binding template="ToastGeneric">
              <text>{title}</text>
              <text>{body}</text>
            </binding>
          </visual>
        </toast>
"@
        $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
        $xml.LoadXml($template)
        $toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
        [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier("pomo").Show($toast)
        "#
        );
        powershell(&script);
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::Event;

    pub fn play_sound(_event: Event) {}

    pub fn send_desktop(_title: &'static str, _body: &'static str) {}
}
