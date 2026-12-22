# Opens the staged program as a person would, on an empty project, and
# keeps pictures of what is on the screen: for whoever cannot sit at the
# runner. It judges nothing; smoke-windows.ps1 does.
#
#   scripts/ci/screens-windows.ps1 -Bundle stage\OverFlow-<version>-windows-x86_64 -Out shots
#Requires -Version 7
param(
  [Parameter(Mandatory = $true)][string]$Bundle,
  [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = "Continue"
New-Item -ItemType Directory -Force $Out | Out-Null
$exe = Join-Path (Resolve-Path $Bundle).Path "OverFlow.exe"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Shots -Name Native -MemberDefinition @"
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr window);
[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr window, out Rect rect);
public struct Rect { public int Left, Top, Right, Bottom; }
"@
function Shoot($name) {
  $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $picture = New-Object System.Drawing.Bitmap $area.Width, $area.Height
  $canvas = [System.Drawing.Graphics]::FromImage($picture)
  $canvas.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $picture.Save((Join-Path (Resolve-Path $Out).Path "$name.png"))
}
function Click($x, $y) {
  [void][Shots.Native]::SetCursorPos($x, $y)
  Start-Sleep -Milliseconds 300
  [Shots.Native]::mouse_event(2, 0, 0, 0, [System.UIntPtr]::Zero)
  Start-Sleep -Milliseconds 80
  [Shots.Native]::mouse_event(4, 0, 0, 0, [System.UIntPtr]::Zero)
  Start-Sleep -Seconds 4
}
function Open($arguments) {
  $process = if ($arguments) { Start-Process $exe -ArgumentList $arguments -PassThru } else { Start-Process $exe -PassThru }
  Start-Sleep -Seconds 45
  $process.Refresh()
  [void][Shots.Native]::SetForegroundWindow($process.MainWindowHandle)
  Start-Sleep -Seconds 1
  $process
}
$started = Get-Date
$app = Open $null
Shoot "start"
Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue

$project = Join-Path ([IO.Path]::GetTempPath()) "Shots"
New-Item -ItemType Directory -Force $project | Out-Null
Copy-Item (Join-Path $PSScriptRoot "empty-project.json") (Join-Path $project "concat.json")
$app = Open @("--project", $project)
Shoot "editor"
$at = New-Object Shots.Native+Rect
[void][Shots.Native]::GetWindowRect($app.MainWindowHandle, [ref]$at)
Click ($at.Left + 93) ($at.Top + 66)
Shoot "overflow"
Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
Get-ChildItem (Join-Path $env:LOCALAPPDATA "media.zykhor.overflow\logs") -Filter "concat-*.log" -ErrorAction SilentlyContinue |
  Where-Object { $_.LastWriteTime -ge $started } |
  ForEach-Object { Copy-Item $_.FullName (Join-Path $Out "$($_.BaseName).txt") }
