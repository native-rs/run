param([ValidateSet('0.2.1','0.2.2','0.2.3')][string]$Previous = '0.2.1')
# Fresh, disposable CI profile only. No desktop reconfiguration, no external apps.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_OS -ne 'Windows' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') { throw 'Requires GitHub Windows runner' }
$dir = Join-Path $env:LOCALAPPDATA 'Programs\native\Run Preview'
$exe = Join-Path $dir 'Run.exe'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\native.Run.Preview_is1'
$otherKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\native.Run_is1'
$base = Join-Path $env:LOCALAPPDATA 'native\components'
$marker = Join-Path $base 'native.run.path'
$off = Join-Path $base 'native.run.off'
$link = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\native.\Run Preview.lnk'
$otherDir = Join-Path $env:LOCALAPPDATA 'Programs\native\Run'
$built = (Resolve-Path 'target/release/Run.exe').Path
$target = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(\d+\.\d+\.\d+)"').Matches[0].Groups[1].Value
if ([version]$target -le [version]$Previous) { throw "Upgrade gate requires a newer release than v$Previous" }
$new = (Resolve-Path "dist/packages/Run-Preview-Setup-$target-x64.exe").Path
$releases = @{
  '0.2.1' = @{
    File = 'Run-Preview-Setup-0.2.1-x64.exe'
    Length = 17113142
    Sha = '5ec47343a6de262a6fa92d21bd74bac061063fe49ac1d8e8d981366d6eaded81'
    Proof = 'upgrade'
  }
  '0.2.2' = @{
    File = 'Run-Preview-Setup-0.2.2-x64.exe'
    Length = 5684399
    Sha = '6412a5b3210c00f9046cfc91754559aa6a344f5c9182357fa7a588e05611d038'
    Proof = 'previous'
  }
  '0.2.3' = @{
    File = 'Run-Preview-Setup-0.2.3-x64.exe'
    Length = 5684505
    Sha = 'c70c5b0fff0b15e870114a4465a789f776d764ae28b4a36d95d057d68a0fe7f6'
    Proof = 'latest'
  }
}
$historical = $releases[$Previous]
$old = Join-Path $env:RUNNER_TEMP $historical.File
New-Item evidence -ItemType Directory -Force | Out-Null
$checks = [Collections.Generic.List[object]]::new()
$evidence = [ordered]@{ ref = $env:GITHUB_SHA; previous = $Previous; os = (Get-CimInstance Win32_OperatingSystem).Caption; checks = $checks }
function Save { $evidence | ConvertTo-Json -Depth 6 | Set-Content "evidence/$($historical.Proof).json" -Encoding utf8 }
function Check([string]$name,[bool]$ok) {
  $checks.Add(@{name = $name; passed = $ok}); Save
  if (!$ok) { throw $name }; Write-Host "PASS: $name"
}
function Install([string]$path) {
  $p = Start-Process -FilePath $path -ArgumentList '/silent' -PassThru
  try {
    $null = $p.Handle
    if (!$p.WaitForExit(120000)) { [void]$p.Kill(); throw "Timed out: $path" }
    if ($p.ExitCode -ne 0) { throw "Failure $($p.ExitCode): $path" }
  } finally { $p.Dispose() }
}
function Start-ForCode([string]$path) {
  $p=Start-Process $path -ArgumentList '/silent' -PassThru
  try { $null=$p.Handle; if (!$p.WaitForExit(30000)) { $p.Kill(); throw 'setup start timed out' }; return $p.ExitCode } finally { $p.Dispose() }
}
function Installed([string]$version) {
  $reg = Get-ItemProperty $key
  Check "$version ARP identity, display version, and install directory" ($reg.DisplayVersion -eq $version -and $reg.DisplayName -eq 'Run Preview' -and [string]$reg.InstallLocation -eq $dir)
  Check "$version no duplicate install or second ARP" (!(Test-Path $otherKey) -and !(Test-Path $otherDir))
  Check "$version Run executable and correct discovery marker" ((Test-Path $exe -PathType Leaf) -and [IO.File]::ReadAllText($marker) -eq $exe)
  Check "$version working uninstall command points inside the same directory" ((Test-Path (Join-Path $dir 'Uninstall.exe')) -and ([string]$reg.UninstallString).Contains((Join-Path $dir 'Uninstall.exe'),[StringComparison]::OrdinalIgnoreCase))
  $sh = New-Object -ComObject WScript.Shell
  Check "$version real Start Menu shortcut points to installed Run" ((Test-Path $link) -and $sh.CreateShortcut($link).TargetPath -eq $exe)
}
function Launch([string]$version) {
  # Start through Explorer's .lnk association, not the build output.
  Start-Process -FilePath $link
  $app = $null; $until = [DateTime]::UtcNow.AddSeconds(25)
  try {
    do {
      Start-Sleep -Milliseconds 250
      $app = Get-Process -Name Run -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe -and $_.MainWindowHandle -ne 0 } | Select-Object -First 1
    } until ($null -ne $app -or [DateTime]::UtcNow -gt $until)
    Check "$version installed shortcut starts a responsive native window" ($null -ne $app -and $app.Responding -and $app.MainWindowTitle -in 'Run', 'native. / Run')
  } finally {
    if ($null -ne $app) {
      [void]$app.CloseMainWindow()
      if (!$app.WaitForExit(7000)) { $app.Kill(); $app.WaitForExit(); throw "$version ignored close" }
      $app.Dispose()
    }
  }
}
try {
  Check 'fresh unfurnished profile' (!(Test-Path $dir) -and !(Test-Path $key) -and !(Test-Path $otherKey) -and !(Test-Path $marker) -and !(Test-Path $off) -and !(Test-Path $link))
  Invoke-WebRequest "https://github.com/native-rs/run/releases/download/v${Previous}/$($historical.File)" -OutFile $old
  $evidence.oldSetup = (Get-FileHash $old -Algorithm SHA256).Hash
  $evidence.newSetup = (Get-FileHash $new -Algorithm SHA256).Hash
  Check 'historical release matches pinned length and SHA-256' ((Get-Item $old).Length -eq $historical.Length -and $evidence.oldSetup -eq $historical.Sha)
  Install $old; Installed $Previous; Launch $Previous
  $evidence.oldExe = (Get-FileHash $exe).Hash
  $foreign = Join-Path $dir 'user-owned.txt'
  [IO.File]::WriteAllText($foreign,'preserve me')
  [IO.File]::WriteAllText($off,'')
  Install $new; Installed $target
  $evidence.newExe = (Get-FileHash $exe).Hash
  Check 'candidate replaced exact executable in place' ($evidence.newExe -eq (Get-FileHash $built).Hash -and $evidence.newExe -ne $evidence.oldExe)
  Check 'upgrade preserves opt-out and user-owned file' ((Test-Path $off) -and [IO.File]::ReadAllText($foreign) -ceq 'preserve me')
  Launch $target
  Install (Join-Path $dir 'Uninstall.exe')
  $cleanupWatch=[Diagnostics.Stopwatch]::StartNew()
  $pending=Join-Path $dir 'Uninstall.exe'
  $evidence.stillPresentAtReturn=(Test-Path -LiteralPath $pending)
  Check 'uninstall removes exe, shortcut, ARP, and own discovery marker' (!(Test-Path $exe) -and !(Test-Path $key) -and !(Test-Path $link) -and !(Test-Path $marker))
  Check 'uninstall preserves opt-out and user file' ((Test-Path $off) -and [IO.File]::ReadAllText($foreign) -ceq 'preserve me')
  $reuse=$false
  if (Test-Path -LiteralPath $pending) {
    $evidence.immediateReinstallStartedMs=$cleanupWatch.ElapsedMilliseconds
    $code=Start-ForCode $new
    $evidence.immediateReinstallExit=$code
    $evidence.immediateReinstallEndedMs=$cleanupWatch.ElapsedMilliseconds
    if ($code -eq 1) {
      Check 'immediate retry while cleanup is pending fails closed' (!(Test-Path $key) -and !(Test-Path $exe) -and !(Test-Path $marker) -and (Test-Path $off) -and [IO.File]::ReadAllText($foreign) -ceq 'preserve me')
      $log=Join-Path $env:LOCALAPPDATA 'native/setup/native.run.log'
      if (Test-Path $log) { $evidence.lastSetupDiagnostic=(Get-Content $log -Tail 1) }
      Save
    } elseif ($code -eq 0) {
      # The old executable may already have disappeared while starting the new process.
      Start-Sleep -Seconds 3
      Installed $target; $reuse=$true
    } else { throw "Unexpected immediate-reinstall exit $code" }
  }
  if (!$reuse) {
    while ((Test-Path -LiteralPath $pending) -and $cleanupWatch.ElapsedMilliseconds -lt 12000) {
      Start-Sleep -Milliseconds 25
    }
    $evidence.cleanupGoneObservedMs=$cleanupWatch.ElapsedMilliseconds
    Write-Host "Cleanup observed: present at return=$($evidence.stillPresentAtReturn); immediate start=$($evidence.immediateReinstallStartedMs)ms exit=$($evidence.immediateReinstallExit) at $($evidence.immediateReinstallEndedMs)ms; gone at $($evidence.cleanupGoneObservedMs)ms; $($evidence.lastSetupDiagnostic)"
    Check 'deferred uninstaller cleanup completed without manual file deletion' (!(Test-Path -LiteralPath $pending))
    Install $new; Installed $target
  }
  $otherOwner = Join-Path $env:RUNNER_TEMP 'a different installation\Run.exe'
  [IO.File]::WriteAllText($marker,$otherOwner)
  Install (Join-Path $dir 'Uninstall.exe')
  Check 'uninstall leaves discovery record owned by a different installation unchanged' ((Test-Path $marker) -and [IO.File]::ReadAllText($marker) -ceq $otherOwner)
} catch {
  $evidence.failure = $_.Exception.Message; Save; throw
}
