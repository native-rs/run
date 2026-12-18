param([string]$Exe)
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:GITHUB_REPOSITORY -cne 'native-rs/run' -or
    $env:GITHUB_REF -cne 'refs/heads/qa/run-viewport-caption-62') {
    throw 'Only the disposable hosted Run QA branch'
}
$exe=(Resolve-Path -LiteralPath $Exe).Path
$out=(New-Item evidence -ItemType Directory -Force).FullName
$box=(New-Item (Join-Path $env:RUNNER_TEMP "run-sdk1-$PID") -ItemType Directory).FullName
Add-Type -AssemblyName System.Drawing,System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class RunQa {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L,T,R,B; }
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, uint attr, out int value, uint size);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
  [StructLayout(LayoutKind.Sequential)] public struct Point {public int X,Y;}
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref Point p);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Point p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint which);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
  public static uint Owner(IntPtr h) {
    uint pid; GetWindowThreadProcessId(h, out pid); return pid;
  }
}
'@
[void][RunQa]::SetProcessDPIAware()
$stock=[RunQa]::GetShellWindow()
if ($stock -eq [IntPtr]::Zero) { throw 'No stock Windows desktop' }
$wsh=New-Object -ComObject WScript.Shell
function Wait-For([string]$Description,[scriptblock]$Condition) {
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do {
        [Windows.Forms.Application]::DoEvents()
        if (& $Condition) { return }
        Start-Sleep -Milliseconds 75
    } while ($clock.ElapsedMilliseconds -lt 10000)
    throw "$Description did not settle (expected in 10s)"
}
function Focus-Run($p) {
    [void]$wsh.AppActivate($p.Id)
    Wait-For 'Run owns the foreground' { [RunQa]::Owner([RunQa]::GetForegroundWindow()) -eq $p.Id }
}
function Send-Run($p,[string]$keys) {
    if ([RunQa]::Owner([RunQa]::GetForegroundWindow()) -ne $p.Id) { throw 'Focus changed before input' }
    $wsh.SendKeys($keys)
    Start-Sleep -Milliseconds 300
}
function Geometry($p) {
    $p.Refresh()
    $h=$p.MainWindowHandle
    $outer=[RunQa+Rect]::new()
    $client=[RunQa+Rect]::new()
    if ([RunQa]::Owner($h) -ne $p.Id -or ![RunQa]::GetWindowRect($h,[ref]$outer) -or
        ![RunQa]::GetClientRect($h,[ref]$client)) { throw 'Missing owned Run window' }
    $dpi=[RunQa]::GetDpiForWindow($h)
    if (!$dpi) { throw 'No DPI' }
    return @{ x=$outer.L; y=$outer.T; w=$outer.R-$outer.L; h=$outer.B-$outer.T; dpi=$dpi;
              contentHeight=[Math]::Round(($client.B-$client.T)*96/$dpi);
              contentWidth=[Math]::Round(($client.R-$client.L)*96/$dpi) }
}
function Position($p,$base,$height) {
    Wait-For "client height of $height" { [Math]::Abs((Geometry $p).contentHeight-$height) -le 3 }
    $g=Geometry $p
    if ($g.x -ne $base.x -or $g.y -ne $base.y -or $g.w -ne $base.w) { throw 'Search anchor or width moved' }
    $g
}
function Capture($p,$name) {
    Write-Host "capture $name"
    $g=Geometry $p
    $img=[Drawing.Bitmap]::new($g.w,$g.h)
    $canvas=[Drawing.Graphics]::FromImage($img)
    try {
        $canvas.CopyFromScreen($g.x,$g.y,0,0,$img.Size)
        $img.Save((Join-Path $out "$name.png"))
    } finally { $canvas.Dispose(); $img.Dispose() }
}
function Owned-Point($p,[int]$x,[int]$y) {
    $g=Geometry $p
    if ([RunQa]::Owner([RunQa]::GetForegroundWindow()) -ne $p.Id -or $x -lt 0 -or $x -ge $g.contentWidth -or $y -lt 0 -or $y -ge $g.contentHeight) { throw 'Target is not inside focused test Run' }
    $pt=[RunQa+Point]::new()
    $pt.X=[int]($x*$g.dpi/96); $pt.Y=[int]($y*$g.dpi/96)
    if (![RunQa]::ClientToScreen($p.MainWindowHandle,[ref]$pt) -or [RunQa]::GetAncestor([RunQa]::WindowFromPoint($pt),2) -ne $p.MainWindowHandle) { throw 'Pointer target not owned by test Run' }
    $pt
}
function Move-Owned($p,[int]$x,[int]$y) {
    $pt=Owned-Point $p $x $y
    if (![RunQa]::SetCursorPos($pt.X,$pt.Y)) { throw 'Pointer could not move' }
}
function Click-Owned($p,[int]$x,[int]$y) {
    Move-Owned $p $x $y
    [RunQa]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
    [RunQa]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
}
function Pixel($p,[int]$x,[int]$y) {
    $pt=Owned-Point $p $x $y
    $img=[Drawing.Bitmap]::new(1,1); $canvas=[Drawing.Graphics]::FromImage($img)
    try { $canvas.CopyFromScreen($pt.X,$pt.Y,0,0,$img.Size); $img.GetPixel(0,0) }
    finally { $canvas.Dispose(); $img.Dispose() }
}
function Caption-Probe($p) {
    $g=Geometry $p
    $pt=[RunQa+Point]::new()
    if ([RunQa]::Owner([RunQa]::GetForegroundWindow()) -ne $p.Id -or ![RunQa]::ClientToScreen($p.MainWindowHandle,[ref]$pt)) { throw 'No foreground caption' }
    $pt.X += [int](190*$g.dpi/96); $pt.Y -= [int](12*$g.dpi/96)
    if ($pt.Y -lt $g.y -or [RunQa]::GetAncestor([RunQa]::WindowFromPoint($pt),2) -ne $p.MainWindowHandle) { throw 'Caption pixel not inside the owned native frame' }
    $bit=0
    if ([RunQa]::DwmGetWindowAttribute($p.MainWindowHandle,20,[ref]$bit,4) -lt 0) { throw 'DWM immersive flag unsupported in hosted test' }
    $img=[Drawing.Bitmap]::new(1,1); $canvas=[Drawing.Graphics]::FromImage($img)
    try { $canvas.CopyFromScreen($pt.X,$pt.Y,0,0,$img.Size); $c=$img.GetPixel(0,0); @{bit=$bit; rgb=$c.Name; r=$c.R; g=$c.G; b=$c.B} }
    finally { $canvas.Dispose(); $img.Dispose() }
}
function Empty-Gutter($p,[int]$y) {
    Move-Owned $p 6 16
    Start-Sleep -Milliseconds 250
    $before=Pixel $p 304 $y
    Move-Owned $p 330 $y
    Start-Sleep -Milliseconds 300
    $after=Pixel $p 304 $y
    if ($before.ToArgb() -ne $after.ToArgb()) { throw "Invisible list row received hover in gutter $y ($($before.Name) -> $($after.Name))" }
    return $before.Name
}
function Set-Theme([string]$name) {
    $dir=New-Item (Join-Path $box 'native/core') -ItemType Directory -Force
    $json=@{schema=1;shared=@{theme=$name;notifications=$true};shortcuts=@{}} | ConvertTo-Json -Compress
    [IO.File]::WriteAllText((Join-Path $dir.FullName 'settings.v1.json'),$json)
}
function Start-Run {
    $start=[Diagnostics.ProcessStartInfo]::new($exe)
    $start.UseShellExecute=$false
    $start.Environment['LOCALAPPDATA']=$box
    $app=[Diagnostics.Process]::Start($start)
    Wait-For 'the real Run window' {
        $app.Refresh()
        if ($app.HasExited) { throw "Run exited with $($app.ExitCode)" }
        return $app.MainWindowHandle -ne 0
    }
    return $app
}
function Stop-Run($p) {
    if ($p -and !$p.HasExited) {
        [void]$p.CloseMainWindow()
        if (!$p.WaitForExit(6000)) { $p.Kill(); throw 'Owned Run did not exit' }
    }
}
if (Get-Process -Name Run,native-host,Hub -ErrorAction SilentlyContinue) { throw 'Refusing a nonempty QA session' }
$p=$null
try {
    Set-Theme 'light'
    $p=Start-Run
    Focus-Run $p
    Wait-For 'compact empty window' { (Geometry $p).contentHeight -eq 124 }
    $empty=Geometry $p
    if ($empty.contentWidth -ne 560) { throw "Unexpected client width $($empty.contentWidth)" }
    Wait-For 'light surface' { (Pixel $p 3 62).R -gt 160 }
    Capture $p '00-empty-light'
    Stop-Run $p
    $p=$null
    # Two harmless windowless programs: each records its own name only.
    $compiler="$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe"
    $stub=Join-Path $box 'Fixture.cs'
    @'
using System;
using System.IO;
using System.Diagnostics;
public static class Fixture {
    public static void Main() {
        var name = Path.GetFileNameWithoutExtension(Process.GetCurrentProcess().MainModule.FileName);
        if (name != "Path" && name != "Pack") throw new InvalidOperationException();
        File.AppendAllText(Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA"), "receipts"), name+"\n");
    }
}
'@ | Set-Content -LiteralPath $stub -Encoding UTF8
    $pathDir=(New-Item (Join-Path $box 'Programs/native Path') -ItemType Directory -Force).FullName
    $packDir=(New-Item (Join-Path $box 'Programs/native/Pack') -ItemType Directory -Force).FullName
    $fixture=Join-Path $pathDir 'Path.exe'
    & $compiler /nologo /target:winexe "/out:$fixture" $stub
    if ($LASTEXITCODE -ne 0) { throw 'Fixture compile failed' }
    Copy-Item -LiteralPath $fixture -Destination (Join-Path $packDir 'Pack.exe')
    $markers=(New-Item (Join-Path $box 'native/components') -ItemType Directory -Force).FullName
    $pathOff=Join-Path $markers 'native.path.off'
    $packOff=Join-Path $markers 'native.pack.off'
    $receipt=Join-Path $box 'receipts'
    $p=Start-Run
    Focus-Run $p
    Wait-For 'two applications' { (Geometry $p).contentHeight -in 161..167 }
    $base=Geometry $p
    Send-Run $p '{DOWN}'  # select Pack (second row)
    [IO.File]::WriteAllText($pathOff,'')
    $null=Position $p $base 124
    [IO.File]::Delete($pathOff)
    $null=Position $p $base 164
    Capture $p '01-pack-restored-in-second-row'
    Send-Run $p '{ENTER}'
    Wait-For 'one fixture receipt' { [IO.File]::Exists($receipt) }
    if ([IO.File]::ReadAllText($receipt) -cne "Pack`n") { throw 'Enter ran the wrong row after reorder' }

    [IO.File]::WriteAllText($packOff,'')
    $null=Position $p $base 124
    Capture $p '02-disabled-no-selection'
    Send-Run $p '{ENTER}'
    Start-Sleep -Milliseconds 1200
    if ([IO.File]::ReadAllText($receipt) -cne "Pack`n") { throw 'Disabled command silently launched another app' }
    Send-Run $p '{DOWN}'
    Send-Run $p '{ENTER}'
    Wait-For 'explicit Path selection' { [IO.File]::ReadAllText($receipt) -ceq "Pack`nPath`n" }
    Start-Sleep -Milliseconds 600
    if ([IO.File]::ReadAllText($receipt) -cne "Pack`nPath`n") { throw 'Duplicate dispatch' }
    [IO.File]::Delete($packOff)
    $null=Position $p $base 164
    # Tab moves to Refresh. Enter here must not launch the current selection.
    Send-Run $p '{TAB}'
    Capture $p '03-refresh-focused'
    Send-Run $p '{ENTER}'
    if ([IO.File]::ReadAllText($receipt) -cne "Pack`nPath`n") { throw 'Refresh focus launched a command' }
    Send-Run $p '+{TAB}'
    Send-Run $p 'pack'
    $one=Position $p $base 124
    if ($one.contentWidth -ne 560 -or $one.contentHeight -ne 124) { throw 'Expected 560 by 124 at one row' }
    Send-Run $p '{ESC}'
    $null=Position $p $base 164
    Move-Owned $p 6 16
    Start-Sleep -Milliseconds 400
    $idle=Pixel $p 304 108
    # Sample outside the pointer shape but inside the same row.
    Move-Owned $p 330 108
    Wait-For 'unselected second row visually changes on hover' { (Pixel $p 304 108).ToArgb() -ne $idle.ToArgb() }
    $hover=Pixel $p 304 108
    Capture $p '04-pack-hover'
    Click-Owned $p 330 108
    Start-Sleep -Milliseconds 70
    Click-Owned $p 330 108
    Wait-For 'at least one mouse dispatch' { ([IO.File]::ReadAllText($receipt)).Length -gt 10 }
    Start-Sleep -Milliseconds 700
    if ([IO.File]::ReadAllText($receipt) -cne "Pack`nPath`nPack`n") { throw 'Duplicate or wrong mouse dispatch' }
    Write-Host 'Double click dispatched exactly one Pack. Typing path without refocus.'
    Send-Run $p 'path'
    $null=Position $p $base 124
    Send-Run $p '{ENTER}'
    Wait-For 'search retained focus after click' { [IO.File]::ReadAllText($receipt) -ceq "Pack`nPath`nPack`nPath`n" }
    Send-Run $p '{ESC}'
    $null=Position $p $base 164
    foreach ($rel in @('Programs/Srez/Srez.exe','Programs/Buffer/Buffer.exe','Programs/native/Flow/Flow.exe','Programs/native/Shift/Shift.exe')) {
        $dst=Join-Path $box $rel
        [void](New-Item (Split-Path -Parent $dst) -ItemType Directory -Force)
        [IO.File]::WriteAllBytes($dst,[byte[]]@(0))
    }
    $five=Position $p $base 284
    if ($five.contentWidth -ne 560 -or $five.contentHeight -ne 284) { throw 'Expected 560 by 284 at five rows' }
    Move-Owned $p 6 16
    $light=Pixel $p 3 62
    $captionLight=Caption-Probe $p
    if ($captionLight.bit -ne 0) { throw 'The light preset did not reach the native title bar' }
    $bottomLight=Empty-Gutter $p 252
    Capture $p '05-five-light'
    Set-Theme 'dark'
    Wait-For 'the real catalog switches to dark theme' { (Pixel $p 3 62).R -lt 100 }
    $dark=Pixel $p 3 62
    $null=Position $p $base 284
    Send-Run $p '{DOWN 5}'
    Wait-For 'native Windows caption follows dark client' {
        $c=Caption-Probe $p; $c.bit -eq 1 -and ($captionLight.r-$c.r) -gt 40
    }
    $captionDark=Caption-Probe $p
    $topDark=Empty-Gutter $p 44
    $bottomDark=Empty-Gutter $p 252
    Capture $p '06-five-dark-scrolled'
    Set-Theme 'light'
    Wait-For 'native caption returns to light without recreating the window' {
        $c=Caption-Probe $p; $c.bit -eq 0 -and [Math]::Abs($c.r-$captionLight.r) -lt 5
    }
    $null=Position $p $base 284
    Capture $p '07-light-restored'
    if ($light.R -le 160 -or ($light.R - $dark.R) -lt 85) { throw 'No measurable appearance change' }
    if ([IO.File]::ReadAllText($receipt) -cne "Pack`nPath`nPack`nPath`n") { throw 'Unexpected command from overflow/theme change' }
    if ([RunQa]::GetShellWindow() -ne $stock) { throw 'Stock desktop changed' }
    @{
        source=$env:GITHUB_SHA; exeSha=(Get-FileHash $exe).Hash
        captionLight=$captionLight; captionDark=$captionDark; lightRestored=$true
        lightBottomGutter=$bottomLight; darkTopGutter=$topDark; darkBottomGutter=$bottomDark
        receipts=@(Get-Content -LiteralPath $receipt)
        selectedPackSurvivedReorder=$true
        disabledEnterWasNoOp=$true
        explicitNextLaunchedPath=$true
        stockUnchanged=$true; dpi=$base.dpi
        empty=$empty; filtered=$one; overflow=$five
        lightSurface=$light.Name; darkSurface=$dark.Name; idleRow=$idle.Name; hoveredRow=$hover.Name
        tabRefreshNoExecute=$true; focusReturnedToInput=$true; doubleClickSingleLaunch=$true
    } | ConvertTo-Json -Depth 3 | Set-Content (Join-Path $out 'proof.json')
} catch { if ($p -and !$p.HasExited) { try { Capture $p 'failure' } catch {} }; throw } finally { Stop-Run $p }
