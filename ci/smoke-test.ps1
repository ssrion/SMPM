# Starts the app on a real Windows desktop and checks that its text is really on
# screen in the taskbar, also after Explorer restarts, and gone once the app is
# closed. Prints a preview of the pixels and saves screenshots.
param([string]$Exe = "target\release\smpm.exe", [string]$Out = "smoke")
$ErrorActionPreference = "Stop"

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, IntPtr title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string cls, IntPtr title);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
}
"@
[void][Win]::SetProcessDpiAwarenessContext([IntPtr](-4))
New-Item -ItemType Directory -Force $Out | Out-Null

function Rect($h) {
    $r = New-Object Win+RECT
    [void][Win]::GetWindowRect($h, [ref]$r)
    "$($r.L),$($r.T) $($r.R - $r.L)x$($r.B - $r.T)"
}

function Taskbar { [Win]::FindWindowW("Shell_TrayWnd", [IntPtr]::Zero) }

function Screenshot($name) {
    $r = New-Object Win+RECT
    [void][Win]::GetWindowRect((Taskbar), [ref]$r)
    $bmp = New-Object Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path (Resolve-Path $Out) "$name.png"))
    $g.Dispose(); $bmp.Dispose()
}

# Counts screen pixels that stand out from the taskbar behind them, and prints them.
function Count-Ink($r, $stage) {
    $w = $r.R - $r.L; $h = $r.B - $r.T
    $bmp = New-Object Drawing.Bitmap $w, $h
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
    $light = foreach ($y in 0..($h - 1)) { foreach ($x in 0..($w - 1)) { $bmp.GetPixel($x, $y).GetBrightness() * 255 } }
    $g.Dispose(); $bmp.Dispose()
    $background = ($light | Sort-Object)[[int]($light.Count / 2)]
    $ink = 0
    Write-Host "--- $stage (background brightness $([int]$background) of 255)"
    foreach ($y in 0..($h - 1)) {
        $line = ""
        foreach ($x in 0..($w - 1)) {
            $d = [Math]::Abs($light[$y * $w + $x] - $background)
            if ($d -gt 60) { $ink++ }
            $line += if ($d -gt 130) { "#" } elseif ($d -gt 60) { "+" } else { " " }
        }
        if ($line.Trim()) { Write-Host "|$line|" }
    }
    $ink
}

# The widget only counts if it is visible and inside the current taskbar.
function Wait-Widget($stage) {
    foreach ($i in 1..40) {
        $bar = Taskbar
        if ($bar -ne [IntPtr]::Zero) {
            $w = [Win]::FindWindowExW($bar, [IntPtr]::Zero, "SpeedMonitorProMaxWidget", [IntPtr]::Zero)
            if ($w -ne [IntPtr]::Zero -and [Win]::IsWindowVisible($w)) {
                $tray = [Win]::FindWindowExW($bar, [IntPtr]::Zero, "TrayNotifyWnd", [IntPtr]::Zero)
                Start-Sleep 3
                $r = New-Object Win+RECT
                [void][Win]::GetWindowRect($w, [ref]$r)
                $ink = Count-Ink $r $stage
                Write-Host "::notice title=Smoke test, ${stage}::$ink text pixels | widget $(Rect $w) | taskbar $(Rect $bar) | tray $(Rect $tray)"
                if ($ink -lt 100) { throw "${stage}: the widget is in the taskbar but its text is not on screen" }
                $script:spot = $r
                return
            }
        }
        Start-Sleep -Milliseconds 500
    }
    throw "${stage}: the widget did not appear in the taskbar"
}

if ((Taskbar) -eq [IntPtr]::Zero) {
    Write-Host "::warning title=Smoke test::This machine has no taskbar, so the check was skipped"
    exit 0
}

# Some capped traffic, so the preview shows a real speed. Fine if it fails.
$url = "https://static.rust-lang.org/dist/rust-1.88.0-x86_64-pc-windows-msvc.msi"
$download = Start-Process curl.exe "-sL --limit-rate 2M -m 60 -o NUL $url" -PassThru -NoNewWindow

$app = Start-Process $Exe -PassThru
try {
    Wait-Widget "first start"
    Screenshot "first-start"

    Stop-Process -Name explorer -Force
    Start-Sleep 3
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
    Wait-Widget "after Explorer restart"
    Screenshot "after-restart"

    if ($app.HasExited) { throw "the app stopped by itself" }

    Stop-Process -Id $app.Id -Force
    Start-Sleep 2
    $ink = Count-Ink $spot "after closing the app"
    if ($ink -ge 20) { throw "something is still drawn in the taskbar after closing the app" }
} finally {
    foreach ($p in $app, $download) { if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force } }
}
