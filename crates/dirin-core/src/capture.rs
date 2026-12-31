//! Screen capture to JPEG. Linux uses grim (Wayland) or ImageMagick import
//! (X11); Windows uses System.Drawing through PowerShell.

use std::process::Command;

/// Capture the primary screen as JPEG bytes.
pub fn capture_screen_jpeg(quality: u8) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        return capture_windows(quality);
    }
    #[cfg(not(windows))]
    {
        let q = quality.clamp(10, 95);
        let mut errors = Vec::new();
        if std::env::var("WAYLAND_DISPLAY").map(|v| !v.is_empty()).unwrap_or(false) {
            if let Ok(out) = Command::new("grim").args(["-t", "jpeg", "-q", &q.to_string(), "-"]).output() {
                if out.status.success() && out.stdout.len() > 100 && out.stdout[0] == 0xff && out.stdout[1] == 0xd8 {
                    return Ok(out.stdout);
                }
                errors.push(format!("grim: {}", String::from_utf8_lossy(&out.stderr).trim()));
            }
        }
        if let Ok(out) = Command::new("import")
            .args(["-window", "root", "-quality", &q.to_string(), "jpeg:-"])
            .output()
        {
            if out.status.success() && out.stdout.len() > 100 && out.stdout[0] == 0xff && out.stdout[1] == 0xd8 {
                return Ok(out.stdout);
            }
            errors.push(format!("import: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Err(format!(
            "screen capture failed (install grim or imagemagick): {}",
            errors.join("; ")
        ))
    }
}

#[cfg(windows)]
fn capture_windows(quality: u8) -> Result<Vec<u8>, String> {
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$codec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' }
$params = New-Object System.Drawing.Imaging.EncoderParameters 1
$params.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), ([long]$env:DIRIN_JPEG_Q)
$ms = New-Object System.IO.MemoryStream
$bmp.Save($ms, $codec, $params)
[Console]::Out.Write([Convert]::ToBase64String($ms.ToArray()))
$g.Dispose(); $bmp.Dispose(); $ms.Dispose()
"#;
    let mut command = Command::new("powershell");
    command
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .env("DIRIN_JPEG_Q", quality.clamp(10, 95).to_string());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let out = command
        .output()
        .map_err(|e| format!("cannot run powershell: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "screen capture failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text: String = String::from_utf8_lossy(&out.stdout).trim().to_string();
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(text.as_bytes())
        .map_err(|e| format!("bad capture output: {e}"))?;
    if bytes.len() < 100 {
        return Err("empty screen capture".into());
    }
    Ok(bytes)
}
