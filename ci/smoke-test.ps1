# Starts the app on a real Windows desktop and checks that it gets into the
# taskbar, then does so again after Explorer restarts. Saves a screenshot.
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

# The widget only counts if it is visible and inside the current taskbar.
function Wait-Widget($stage) {
    foreach ($i in 1..40) {
        $bar = Taskbar
        if ($bar -ne [IntPtr]::Zero) {
            $w = [Win]::FindWindowExW($bar, [IntPtr]::Zero, "SpeedMonitorProMaxWidget", [IntPtr]::Zero)
            if ($w -ne [IntPtr]::Zero -and [Win]::IsWindowVisible($w)) {
                $tray = [Win]::FindWindowExW($bar, [IntPtr]::Zero, "TrayNotifyWnd", [IntPtr]::Zero)
                Write-Host "::notice title=Smoke test, $stage::widget $(Rect $w) | taskbar $(Rect $bar) | tray $(Rect $tray)"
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

$app = Start-Process $Exe -PassThru
try {
    Wait-Widget "first start"
    Start-Sleep 2
    Screenshot "first-start"

    Stop-Process -Name explorer -Force
    Start-Sleep 3
    if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
    Wait-Widget "after Explorer restart"
    Start-Sleep 2
    Screenshot "after-restart"

    if ($app.HasExited) { throw "the app stopped by itself" }
} finally {
    if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
}
