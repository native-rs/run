param([string]$Exe)
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:GITHUB_REPOSITORY -cne 'native-rs/run' -or
    $env:GITHUB_REF -cne 'refs/heads/qa/run-compact-launcher') {
    throw 'Only the disposable hosted Run QA branch'
}
$exe=(Resolve-Path -LiteralPath $Exe).Path
$out=(New-Item evidence -ItemType Directory -Force).FullName
$box=(New-Item (Join-Path $env:RUNNER_TEMP "run-geometry-$PID") -ItemType Directory).FullName
Add-Type -AssemblyName System.Drawing,System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class RunQa {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L,T,R,B; }
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern IntPtr GetShellWindow();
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
    throw "$Description did not settle"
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
    $g=Geometry $p
    $img=[Drawing.Bitmap]::new($g.w,$g.h)
    $canvas=[Drawing.Graphics]::FromImage($img)
    try {
        $canvas.CopyFromScreen($g.x,$g.y,0,0,$img.Size)
        $img.Save((Join-Path $out "$name.png"))
    } finally { $canvas.Dispose(); $img.Dispose() }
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
$original=$null
$p=$null
$foreign=$null
try {
    $original=Start-Run
    Focus-Run $original
    $zero=Geometry $original
    if ($zero.contentHeight -notin 121..127 -or $zero.contentWidth -notin 557..563) { throw 'Oversized initial window' }
    Capture $original '01-empty'
    Send-Run $original 'w'
    Capture $original '02-empty-typing'
    Send-Run $original '{ESC}'
    if ($original.HasExited) { throw 'The first Escape did not clear the query' }
    Send-Run $original '{ESC}'
    if (!$original.WaitForExit(6000)) { throw 'Second Escape did not close the empty launcher' }

    # Known test-only programs: only Pack.exe can execute; it writes one line
    # to this throwaway directory. Other catalog records are inert files.
    $vsCsc="$env:WINDIR/Microsoft.NET/Framework64/v4.0.30319/csc.exe"
    if (!(Test-Path $vsCsc)) { throw 'Expected a local .NET Framework compiler' }
    $stub=Join-Path $box 'Fixture.cs'
    @'
using System;
using System.IO;
public static class Fixture {
    public static void Main() {
        File.AppendAllText(Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA"),"enter-receipt"),"Pack\n");
    }
}
'@ | Set-Content -LiteralPath $stub -Encoding UTF8
    $entries=@(
        @('Programs/native/Pack','Pack.exe'),
        @('Programs/native Path','Path.exe'),
        @('Programs/Srez','Srez.exe'),
        @('Programs/Buffer','Buffer.exe'),
        @('Programs/native/Flow','Flow.exe'),
        @('Programs/native/Ctrl','Ctrl.exe'),
        @('Programs/native/Shift','Shift.exe')
    )
    foreach ($pair in $entries) {
        $dir=(New-Item (Join-Path $box $pair[0]) -ItemType Directory -Force).FullName
        $path=Join-Path $dir $pair[1]
        if ($pair[1] -eq 'Pack.exe') {
            & $vsCsc /nologo /target:winexe "/out:$path" $stub
            if ($LASTEXITCODE) { exit $LASTEXITCODE }
        } else {
            [IO.File]::WriteAllBytes($path,[byte[]]@(0))
        }
    }
    $p=Start-Run
    Focus-Run $p
    Wait-For 'five visible rows on a populated catalog' { (Geometry $p).contentHeight -in 281..287 }
    $full=Geometry $p
    Capture $p '03-expanded-top'
    Send-Run $p '{DOWN 5}'
    Capture $p '04-expanded-scroll'
    $null=Position $p $full 284
    # Fall back to the real Run search entity without clicking. A single
    # matching result doesn't move the input or resize on equivalent input.
    Send-Run $p 'pack'
    $one=Position $p $full 124
    Capture $p '05-one-result'
    Send-Run $p '{TAB}'
    Capture $p '06-refresh-focus'
    Send-Run $p '+{TAB}'
    Capture $p '07-search-focus'
    Send-Run $p '{ENTER}'
    $receipt=Join-Path $box 'enter-receipt'
    Wait-For 'Enter dispatched the selected local fixture' { Test-Path -LiteralPath $receipt }
    if ((Get-Content -LiteralPath $receipt -Raw) -cne "Pack`n") { throw 'Duplicate or wrong dispatch' }
    Send-Run $p '{ESC}'
    $restored=Position $p $full 284
    Send-Run $p 'xyzxyz'
    $none=Position $p $full 124
    Capture $p '08-no-match'
    Send-Run $p 'zzzz'
    $steady=Position $p $full 124
    if ($none.h -ne $steady.h) { throw 'Jitter while result count remained zero' }

    # Deliberately move focus to our own sibling window; the live catalog
    # expands after the search is cleared, without taking that foreground.
    Send-Run $p '{ESC}'
    $foreign=[Windows.Forms.Form]::new()
    $foreign.Text="Run isolated sibling $PID"
    $foreign.StartPosition='Manual'
    $foreign.Location=[Drawing.Point]::new(0,0)
    $foreign.Size=[Drawing.Size]::new(225,130)
    $foreign.Show()
    $foreign.Activate()
    [void][RunQa]::SetForegroundWindow($foreign.Handle)
    Wait-For 'test-owned sibling owns foreground' { [RunQa]::GetForegroundWindow() -eq $foreign.Handle }
    foreach ($pair in $entries) {
        [IO.File]::Delete((Join-Path (Join-Path $box $pair[0]) $pair[1]))
    }
    $background=Position $p $full 124
    if ([RunQa]::GetForegroundWindow() -ne $foreign.Handle) { throw 'Background catalog resize stole focus' }
    if ([RunQa]::GetShellWindow() -ne $stock) { throw 'Stock desktop changed' }
    @{
        source=$env:GITHUB_SHA; exeSha=(Get-FileHash $exe).Hash
        zero=$zero; full=$full; one=$one; none=$none; steady=$steady; background=$background
        enterFixture=$true; retainedAnchor=$true; backgroundRetainedForeground=$true
        doubleEscape=$true; stockUnchanged=$true; overflowNavigationCaptured=$true
    } | ConvertTo-Json -Depth 5 | Set-Content (Join-Path $out 'proof.json')
} finally {
    if ($foreign) { $foreign.Dispose() }
    Stop-Run $p
    Stop-Run $original
}
