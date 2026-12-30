# Puts the wrong DLL under every name Togl uses beside the exe and starts it. If
# Windows took one of them, Togl could not start or the list would show it.
param([string]$Exe)

$folder = Join-Path $env:RUNNER_TEMP 'planted'
New-Item -ItemType Directory -Force $folder | Out-Null
$copy = Join-Path $folder 'togl.exe'
Copy-Item $Exe $copy
$names = 'dwmapi', 'd2d1', 'dwrite', 'dxva2', 'winhttp', 'powrprof', 'propsys', 'iphlpapi', 'cfgmgr32',
    'comctl32', 'wtsapi32', 'uxtheme', 'magnification', 'wcmapi', 'version', 'dxgi', 'd3d11', 'cryptbase',
    'shlwapi'
foreach ($name in $names) {
    Copy-Item "$env:SystemRoot\System32\version.dll" (Join-Path $folder "$name.dll")
}

$togl = Start-Process $copy -ArgumentList '--background' -PassThru
Start-Sleep -Seconds 8
$running = Get-Process -Name togl -ErrorAction SilentlyContinue
if (-not $running) { "Togl did not start. Exit code: $($togl.ExitCode)"; exit 1 }
$modules = $running | ForEach-Object { $_.Modules } | Select-Object -ExpandProperty FileName
"$(@($modules).Count) modules"
$own = @($modules | Where-Object { $_ -like "$folder*" -and $_ -notlike '*.exe' })
$running | Stop-Process
if ($own) { 'Loaded from its own folder:'; $own; exit 1 }
if (@($modules).Count -lt 20) { 'The list of modules is too short to prove anything.'; exit 1 }
