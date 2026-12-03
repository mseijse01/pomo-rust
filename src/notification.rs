use crate::config::NotifyMode;

/// Play a system sound (Windows).
pub fn play_sound(sound_name: &str) {
    // Try playing from C:\Windows\Media
    let path = format!(r"C:\Windows\Media\{sound_name}");
    // Fire and forget via PowerShell — non-blocking
    let _ = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &format!(
                "(New-Object Media.SoundPlayer '{path}').PlaySync()"
            ),
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Send a Windows toast notification.
pub fn send_toast(title: &str, body: &str) {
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
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Notify based on mode. Called when a timer phase ends.
pub fn notify(mode: &NotifyMode, title: &str, body: &str, sound_file: &str) {
    match mode {
        NotifyMode::Both => {
            play_sound(sound_file);
            send_toast(title, body);
        }
        NotifyMode::Sound => {
            play_sound(sound_file);
        }
        NotifyMode::Desktop => {
            send_toast(title, body);
        }
        NotifyMode::None => {}
    }
}

/// Beep fallback using console beep (works everywhere).
pub fn beep() {
    print!("\x07");
}
