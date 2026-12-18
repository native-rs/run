param([string]$Exe)
$ErrorActionPreference='Stop'
if ($env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:GITHUB_REPOSITORY -cne 'native-rs/run' -or
    $env:GITHUB_REF -cne 'refs/heads/qa/run-selection-stability-62') {
    throw 'Only the disposable hosted Run QA branch'
}
$exe=(Resolve-Path -LiteralPath $Exe).Path
$out=(New-Item evidence -ItemType Directory -Force).FullName
$box=(New-Item (Join-Path $env:RUNNER_TEMP "run-selection-$PID") -ItemType Directory).FullName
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
if (Get-Process -Name Run,native-host,Hub -ErrorAction SilentlyContinue) { throw 'Refusing a nonempty QA session' }
$p=$null
try {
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
    if ([RunQa]::GetShellWindow() -ne $stock) { throw 'Stock desktop changed' }
    @{
        source=$env:GITHUB_SHA; exeSha=(Get-FileHash $exe).Hash
        receipts=@(Get-Content -LiteralPath $receipt)
        selectedPackSurvivedReorder=$true
        disabledEnterWasNoOp=$true
        explicitNextLaunchedPath=$true
        stockUnchanged=$true; dpi=$base.dpi
    } | ConvertTo-Json -Depth 3 | Set-Content (Join-Path $out 'proof.json')
} finally { Stop-Run $p }
