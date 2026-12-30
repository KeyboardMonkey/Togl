# Uses Togl with a real mouse, checks what happens and saves pictures.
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
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, IntPtr e);
    [DllImport("shell32.dll")] public static extern int Shell_NotifyIconGetRect(ref Id id, out Rect r);
    [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint p, ref Rect r, uint f);
    [DllImport("shell32.dll")] static extern IntPtr SHAppBarMessage(uint m, ref Bar b);
    struct Bar { public int Size; public IntPtr Window; public uint Message, Edge; public Rect Place; public IntPtr State; }
    public static void HideTaskbar(bool on) {
        var b = new Bar { Window = FindWindow("Shell_TrayWnd", null), State = (IntPtr)(on ? 1 : 2) };
        b.Size = Marshal.SizeOf(b);
        SHAppBarMessage(10, ref b);
    }
    public static int Room() {
        var r = new Rect();
        SystemParametersInfo(0x30, 0, ref r, 0);
        return r.Bottom;
    }
    public struct Rect { public int Left, Top, Right, Bottom; }
    public struct Id { public int Size; public IntPtr Window; public uint Number; public Guid Guid; }
}
'@

New-Item -ItemType Directory -Force $Out | Out-Null
$folder = Resolve-Path $Out
$settings = Join-Path $env:APPDATA 'Togl\settings.ini'
$failed = @()

function Check($what, $ok) {
    "$(if ($ok) { 'ok    ' } else { 'FAILED' }) $what" | Out-Host
    if (-not $ok) { $script:failed += $what }
}

function Place {
    $r = New-Object Win+Rect
    [void][Win]::GetWindowRect($window, [ref]$r)
    @{ X = $r.Left; Y = $r.Top; W = $r.Right - $r.Left; H = $r.Bottom - $r.Top }
}

function Picture($name, [int]$x, [int]$y, [int]$w, [int]$h) {
    $picture = New-Object Drawing.Bitmap $w, $h
    $size = New-Object Drawing.Size $w, $h
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen($x, $y, 0, 0, $size)
    $picture.Save((Join-Path $folder "$name.png"))
}

function Save($name) {
    Start-Sleep -Milliseconds 600
    $p = Place
    Picture $name ($p.X - 20) ($p.Y - 20) ($p.W + 40) ($p.H + 40)
}

function Screen($name) {
    $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    Picture $name 0 0 $s.Width $s.Height
}

# Places are counted from the window's corner, negative ones from the far side.
function Point([int]$x, [int]$y) {
    $p = Place
    if ($x -lt 0) { $x += $p.W }
    if ($y -lt 0) { $y += $p.H }
    @(($p.X + $x), ($p.Y + $y))
}

function Click([int]$x, [int]$y) {
    $to = Point $x $y
    [void][Win]::SetCursorPos($to[0], $to[1])
    Start-Sleep -Milliseconds 150
    [Win]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero)
    [Win]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}

function Drag($from, $to, $hold = 0) {
    [void][Win]::SetCursorPos($from[0], $from[1])
    Start-Sleep -Milliseconds 150
    [Win]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero)
    foreach ($i in 1..12) {
        $x = $from[0] + ($to[0] - $from[0]) * $i / 12
        $y = $from[1] + ($to[1] - $from[1]) * $i / 12
        [void][Win]::SetCursorPos([int]$x, [int]$y)
        [Win]::mouse_event(1, 0, 0, 0, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 30
    }
    Start-Sleep -Milliseconds (200 + $hold)
    [Win]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}

function Size([int]$w, [int]$h) {
    $p = Place
    Drag @(($p.X + $p.W - 3), ($p.Y + $p.H - 3)) @(($p.X + $w - 3), ($p.Y + $h - 3))
}

function Tiles {
    $line = Get-Content $settings | Where-Object { $_ -like 'layout=*' }
    @($line.Substring(7).Split(','))
}

# An older version is running when the new one starts.
$old = Get-ChildItem test-version\*.exe -ErrorAction SilentlyContinue | Sort-Object Name | Select-Object -First 1
if ($old) {
    $before = Start-Process $old.FullName -PassThru
    Start-Sleep -Seconds 5
}
$clock = [Diagnostics.Stopwatch]::StartNew()
$togl = Start-Process $Exe -ArgumentList '--again' -PassThru
if ($old) {
    [void]$before.WaitForExit(15000)
    "$($old.Name) ended after $($clock.ElapsedMilliseconds) ms"
    Check 'a new version replaces the running old one' ($before.HasExited -and -not $togl.HasExited)
}
Start-Sleep -Seconds 6
$window = [Win]::FindWindow('ToglPanel', 'Togl')
if ($window -eq [IntPtr]::Zero) { "Togl has no window. Exit code: $($togl.ExitCode)"; exit 1 }
# Shown again, in case another window took the focus.
[void][Win]::PostMessage($window, 0x8003, [IntPtr]0, [IntPtr]0)
Start-Sleep -Seconds 2

# The first start.
$path = (Resolve-Path $Exe).Path
$run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').Togl
Check 'starts with Windows, in the background' ($run -eq "`"$path`" --background")
$icon = Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue |
    Get-ItemProperty | Where-Object { $_.ExecutablePath -like '*togl.exe' }
"icon: $($icon.ExecutablePath), visible: $($icon.IsPromoted)"
Check 'the icon is set to stay visible' ($icon.IsPromoted -eq 1)
Save 'first-start'
Screen 'screen'
Click -45 -25

# Pages, the line about Togl, arranging.
Save 'page-1'
Click 25 -25
Save 'about'
# Turning the page brings the dots back in place of that line.
[Win]::mouse_event(0x800, 0, 0, -120, [IntPtr]::Zero)
Save 'page-2'
# The button for admin rights moves the dots of the second page to the left.
[Win]::mouse_event(0x800, 0, 0, -120, [IntPtr]::Zero)
Save 'page-3'
[Win]::mouse_event(0x800, 0, 0, 120, [IntPtr]::Zero)
Start-Sleep -Milliseconds 300
[Win]::mouse_event(0x800, 0, 0, 120, [IntPtr]::Zero)
Start-Sleep -Milliseconds 300
Click -93 25
Save 'arrange'
$before = Tiles
Drag (Point 100 154) (Point 290 282)
$after = Tiles
Check 'a tile moves to where it is dropped' ($after[5] -eq $before[0] -and $after.Count -eq 33)
Drag (Point 190 154) (Point 110 154)
Check 'a tile becomes small' ((Tiles)[0].EndsWith(':s'))
Save 'arrange-small'
$carried = (Tiles)[3]
Drag (Point 270 218) (Point -8 218) 1000
Check 'a tile is carried to the next page' ([array]::IndexOf((Tiles), $carried) -ge 9)
Save 'arrange-page-2'
Click -93 25

# Moving the window, to the side with room to grow.
Drag (Point 150 25) @(190, 45)
$q = Place
Check 'the window moves' ([Math]::Abs($q.X - 40) -lt 6 -and [Math]::Abs($q.Y - 20) -lt 6)

# The grip in the corner while tiles are arranged.
Click -93 25
$p = Place
Drag @(($p.X + $p.W - 14), ($p.Y + $p.H - 14)) @(($p.X + $p.W + 166), ($p.Y + $p.H - 14))
$q = Place
Check 'the window becomes wider while arranging' ([Math]::Abs($q.W - $p.W - 180) -lt 6)
Save 'arrange-wide'
$p = Place
Drag @(($p.X + $p.W - 14), ($p.Y + $p.H - 14)) @(($p.X + $p.W - 194), ($p.Y + $p.H - 14))
Click -93 25

# Resizing the window by its edge.
Size 580 486
$q = Place
Check 'the window becomes wider' ([Math]::Abs($q.W - 580) -lt 6)
Save 'wide'
Size 900 640
Save 'all-on-one-page'
Size 300 300
Save 'small'
Size 392 486

# A new copy started again from the same file only shows the window.
$second = Start-Process $Exe -ArgumentList '--again' -PassThru
[void]$second.WaitForExit(5000)
Check 'the same copy does not start twice' ($second.HasExited -and -not $togl.HasExited)
$link = Join-Path (Split-Path $path) 'togl-link.exe'
[void](New-Item -ItemType HardLink -Path $link -Target $path)
$third = Start-Process $link -ArgumentList '--again' -PassThru
[void]$third.WaitForExit(5000)
Check 'the same file under another name does not replace it' ($third.HasExited -and -not $togl.HasExited)

# Closing and coming back.
Click -27 25
Check 'the cross hides the window' (-not [Win]::IsWindowVisible($window))
Check 'Togl keeps running' (-not $togl.HasExited)
Screen 'screen-closed'
$id = New-Object Win+Id
$id.Size = [Runtime.InteropServices.Marshal]::SizeOf($id)
$id.Window = $window
$id.Number = 1
$r = New-Object Win+Rect
$found = [Win]::Shell_NotifyIconGetRect([ref]$id, [ref]$r)
"icon at $($r.Left),$($r.Top) to $($r.Right),$($r.Bottom), result $found"
[void][Win]::SetCursorPos([int](($r.Left + $r.Right) / 2), [int](($r.Top + $r.Bottom) / 2))
Start-Sleep -Milliseconds 300
[Win]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero)
[Win]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
Start-Sleep -Seconds 1
Check 'a click on the icon opens the window' ([Win]::IsWindowVisible($window))
$q = Place
Check 'the window comes back at its size' ([Math]::Abs($q.W - 392) -lt 6 -and [Math]::Abs($q.H - 486) -lt 6)
[void][Win]::PostMessage($window, 0x100, [IntPtr]0x1B, [IntPtr]0)
Start-Sleep -Seconds 1
Check 'Esc hides the window' (-not [Win]::IsWindowVisible($window))
$togl | Stop-Process
Get-Content $settings

# A first start that the user takes back.
Start-Sleep -Seconds 1
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
Remove-Item $settings
Remove-ItemProperty $runKey -Name Togl
Remove-ItemProperty $icon.PSPath -Name IsPromoted
$togl = Start-Process $Exe -ArgumentList '--again' -PassThru
Start-Sleep -Seconds 6
$window = [Win]::FindWindow('ToglPanel', 'Togl')
[void][Win]::PostMessage($window, 0x8003, [IntPtr]0, [IntPtr]0)
Start-Sleep -Seconds 2
Check 'the second first start sets both again' ((Get-ItemProperty $runKey).Togl -and (Get-ItemProperty $icon.PSPath).IsPromoted -eq 1)
Click -109 -25
Check 'Undo takes the start with Windows back' (-not (Get-ItemProperty $runKey).Togl)
Check 'Undo lets go of the icon' ((Get-ItemProperty $icon.PSPath).IsPromoted -eq 0)

# A taskbar that comes back must not cover the last line.
$room = [Win]::Room()
[Win]::HideTaskbar($true)
Start-Sleep -Seconds 3
$q = Place
$more = [Win]::Room()
"taskbar hidden: window ends at $($q.Y + $q.H), room at $more"
Check 'the window follows a taskbar that hides' ($more -gt $room -and $q.Y + $q.H -gt $room)
[Win]::HideTaskbar($false)
Start-Sleep -Seconds 3
$q = Place
"taskbar back: window ends at $($q.Y + $q.H), room at $([Win]::Room())"
Check 'the window makes room for the taskbar' ([Win]::Room() -eq $room -and $q.Y + $q.H -le $room)

# The tiles that open something, on the second page of a fresh start.
Click 196 -25
Save 'tiles'
Start-Sleep -Milliseconds 900
Save 'tiles-later'
Click 290 154
Save 'language'
Click 60 218
Screen 'cities'
[Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep -Milliseconds 300
# The last city of the list, by its first letter.
Click 60 218
[Windows.Forms.SendKeys]::SendWait('z')
Start-Sleep -Seconds 1
Save 'city'
Check 'the last city can be picked' ((Get-Content $settings) -contains 'city2=Zurich')
Click 335 218
Start-Sleep -Seconds 2
Save 'note'

# The Recycle Bin. Only on a build machine: this empties the real one.
if ($env:CI) {
    Add-Type -AssemblyName Microsoft.VisualBasic
    function Recycle($name) {
        $file = Join-Path $env:RUNNER_TEMP $name
        Set-Content $file ('x' * 5000)
        [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($file, 'OnlyErrorDialogs', 'SendToRecycleBin')
    }
    function Binned { (New-Object -ComObject Shell.Application).Namespace(10).Items().Count }
    function Asking { [Win]::FindWindow('#32770', 'Togl') -ne [IntPtr]::Zero }
    function Answer($keys) { [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 1500 }
    1..3 | ForEach-Object { Recycle "togl-$_.txt" }
    $start = Binned
    "$start items in the Recycle Bin"
    Start-Sleep -Seconds 8
    Click 245 410
    Start-Sleep -Seconds 1
    Screen 'bin-question'
    Check 'the Recycle Bin asks first' ((Asking) -and (Binned) -eq $start -and $start -ge 3)
    Answer '{ENTER}'
    Check 'Enter keeps what is in it' (-not (Asking) -and (Binned) -eq $start)
    Click 245 410
    # Windows leaves a question with Yes and No open on Esc.
    Answer '{ESC}'
    Check 'Esc keeps what is in it' ((Asking) -and (Binned) -eq $start)
    Answer '{ENTER}'
    # A yes that comes with the click itself.
    $to = Point 245 410
    [void][Win]::SetCursorPos($to[0], $to[1])
    [Win]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero)
    [Win]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
    $wait = [Diagnostics.Stopwatch]::StartNew()
    while (-not (Asking) -and $wait.ElapsedMilliseconds -lt 3000) { Start-Sleep -Milliseconds 5 }
    "asked after $($wait.ElapsedMilliseconds) ms"
    Answer 'y'
    Check 'a yes that is too quick does not count' (-not (Asking) -and (Binned) -eq $start)
    # Double-click.
    foreach ($i in 1..2) {
        [Win]::mouse_event(2, 0, 0, 0, [IntPtr]::Zero)
        [Win]::mouse_event(4, 0, 0, 0, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 60
    }
    Start-Sleep -Milliseconds 1500
    Check 'a double-click only asks' ((Asking) -and (Binned) -eq $start)
    # Something new comes in while the question is open.
    Recycle 'togl-4.txt'
    Answer 'y'
    Check 'it asks again when the contents changed' ((Asking) -and (Binned) -eq $start + 1)
    Answer 'y'
    Start-Sleep -Seconds 2
    Check 'yes empties it' (-not (Asking) -and (Binned) -eq 0)
    Save 'bin-empty'
    Click 245 410
    Start-Sleep -Seconds 1
    Check 'an empty one asks nothing' (-not (Asking))
    Save 'bin-already-empty'
}

$had = (Get-Process).Id
Click 245 218
Start-Sleep -Seconds 5
Check 'Togl hides for a screenshot' (-not [Win]::IsWindowVisible($window))
"started: $((Get-Process | Where-Object { $_.Id -notin $had }).Name -join ', ')"
Screen 'snip'
$togl | Stop-Process
if ($failed) { "$($failed.Count) checks failed"; exit 1 }
