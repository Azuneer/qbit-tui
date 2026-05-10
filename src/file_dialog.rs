use std::process::Command;

/// Open a native file dialog to pick .torrent files.
/// Returns a list of absolute file paths selected by the user.
/// Platform-specific implementations:
///   - macOS: uses `osascript` (AppleScript / Finder)
///   - Linux: uses `zenity` or `kdialog`
///   - Windows: uses PowerShell
pub fn pick_torrent_files() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        pick_macos()
    }

    #[cfg(target_os = "linux")]
    {
        pick_linux()
    }

    #[cfg(target_os = "windows")]
    {
        pick_windows()
    }
}

#[cfg(target_os = "macos")]
fn pick_macos() -> Vec<String> {
    // AppleScript that opens a Finder file picker restricted to .torrent files
    let script = r#"
        set fileList to {}
        try
            set theFiles to choose file with prompt "Select torrent files" of type {"torrent"} multiple selections allowed true
            repeat with f in theFiles
                set end of fileList to POSIX path of f
            end repeat
        on error
            return ""
        end try
        set AppleScript's text item delimiters to "\n"
        return fileList as text
    "#;

    let output = Command::new("osascript")
        .arg("-e")
        .arg(script)
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            stdout
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        }
        _ => Vec::new(),
    }
}

#[cfg(target_os = "linux")]
fn pick_linux() -> Vec<String> {
    // Try zenity first, then kdialog
    let zenity = Command::new("zenity")
        .args(&[
            "--file-selection",
            "--multiple",
            "--separator=\n",
            "--file-filter=*.torrent",
            "--title=Select torrent files",
        ])
        .output();

    if let Ok(out) = zenity {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            return stdout
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }

    // Fallback to kdialog
    let kdialog = Command::new("kdialog")
        .args(&[
            "--getopenfilename",
            ":",
            "*.torrent",
            "--multiple",
            "--separate-output",
        ])
        .output();

    if let Ok(out) = kdialog {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            return stdout
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
        }
    }

    Vec::new()
}

#[cfg(target_os = "windows")]
fn pick_windows() -> Vec<String> {
    let ps_script = r#"
        Add-Type -AssemblyName System.Windows.Forms
        $dlg = New-Object System.Windows.Forms.OpenFileDialog
        $dlg.Filter = "Torrent files (*.torrent)|*.torrent"
        $dlg.Multiselect = $true
        $dlg.Title = "Select torrent files"
        if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
            $dlg.FileNames -join "`n"
        }
    "#;

    let output = Command::new("powershell")
        .args(&["-Command", ps_script])
        .output();

    match output {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            stdout
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        }
        _ => Vec::new(),
    }
}
