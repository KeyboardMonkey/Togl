# Starts Togl, turns its pages and saves a picture of each.
param([string]$Exe, [string]$Out)

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Win {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    public struct Rect { public int Left, Top, Right, Bottom; }
}
'@

New-Item -ItemType Directory -Force $Out | Out-Null

function Save($name) {
    $r = New-Object Win+Rect
    [void][Win]::GetWindowRect($window, [ref]$r)
    $size = New-Object Drawing.Size (($r.Right - $r.Left + 40), ($r.Bottom - $r.Top + 40))
    $picture = New-Object Drawing.Bitmap $size.Width, $size.Height
    $canvas = [Drawing.Graphics]::FromImage($picture)
    $canvas.CopyFromScreen(($r.Left - 20), ($r.Top - 20), 0, 0, $size)
    $picture.Save((Join-Path (Resolve-Path $Out) "$name.png"))
    "$name $($r.Left),$($r.Top) $($r.Right - $r.Left) x $($r.Bottom - $r.Top), visible: $([Win]::IsWindowVisible($window))"
}

function Key($code) {
    [void][Win]::PostMessage($window, 0x100, [IntPtr]$code, [IntPtr]0)
    Start-Sleep -Milliseconds 1500
}

$togl = Start-Process $Exe -ArgumentList '--again' -PassThru
Start-Sleep -Seconds 6
$window = [Win]::FindWindow('ToglPanel', 'Togl')
if ($window -eq [IntPtr]::Zero) { "Togl has no window. Exit code: $($togl.ExitCode)"; exit 1 }
# Shown again, in case another window took the focus.
[void][Win]::PostMessage($window, 0x8003, [IntPtr]0, [IntPtr]0)
Start-Sleep -Seconds 3
Save 'page-1'
Key 0x22
Save 'page-2'
Key 0x22
Save 'page-3'
$whole = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object Drawing.Bitmap $whole.Width, $whole.Height
[Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $whole.Size)
$picture.Save((Join-Path (Resolve-Path $Out) 'screen.png'))
Key 0x1B
"after Esc, visible: $([Win]::IsWindowVisible($window))"
$togl | Stop-Process
