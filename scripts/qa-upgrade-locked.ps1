$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') { throw 'Requires isolated disposable GitHub runner' }
$version=(Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(\d+\.\d+\.\d+)"').Matches[0].Groups[1].Value
$NewSetup=(Resolve-Path "dist/packages/Run-Preview-Setup-$version-x64.exe").Path
$dir=Join-Path $env:LOCALAPPDATA 'Programs\native\Run Preview'
$key='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\native.Run.Preview_is1'
$marker=Join-Path $env:LOCALAPPDATA 'native\components\native.run.path'
$old=Join-Path $env:RUNNER_TEMP 'Run-Preview-Setup-0.2.1-x64.exe'
New-Item evidence -Type Directory -Force | Out-Null
if ((Test-Path $dir) -or (Test-Path $key) -or (Test-Path $marker) -or (Get-Process Run -ErrorAction SilentlyContinue)) {throw 'Not a clean profile'}
function Run-Setup([string]$Path) {
  $p=Start-Process $Path -ArgumentList '/silent' -PassThru
  try { $null=$p.Handle; if (!$p.WaitForExit(120000)) { [void]$p.Kill(); throw "Setup timeout: $Path" }; return $p.ExitCode } finally { $p.Dispose() }
}
function Hash([string]$Path) { if (Test-Path -LiteralPath $Path -PathType Leaf) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash } else { 'MISSING' } }
function Snapshot {
  $arp=Get-ItemProperty $key
  [ordered]@{
    arpVersion = $arp.DisplayVersion;
    exeVersion = (Get-Item "$dir\Run.exe").VersionInfo.ProductVersion;
    exe = Hash "$dir\Run.exe"; uninstaller = Hash "$dir\Uninstall.exe";
    manifest = Hash "$dir\native.json"; marker = Hash $marker; userFile = Hash "$dir\my-file.txt";
    arpInstallLocation = $arp.InstallLocation
  }
}
Invoke-WebRequest 'https://github.com/native-rs/run/releases/download/v0.2.1/Run-Preview-Setup-0.2.1-x64.exe' -OutFile $old
if ((Hash $old) -ne '5ec47343a6de262a6fa92d21bd74bac061063fe49ac1d8e8d981366d6eaded81') { throw 'Incorrect release or QA package' }
if ((Run-Setup $old) -ne 0) { throw 'Old installation failed' }
[IO.File]::WriteAllText("$dir\my-file.txt",'user-owned fixture')
$before=Snapshot
if ($before.arpVersion -ne '0.2.1' -or ($before.exe,$before.uninstaller,$before.marker) -contains 'MISSING') { throw 'Historical installation preconditions not met' }
$lock=[IO.File]::Open("$dir\Uninstall.exe",[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read)
try { $exitCode=Run-Setup (Resolve-Path $NewSetup).Path } finally { $lock.Dispose() }
$after=Snapshot
$changed=@($before.Keys | Where-Object { $before[$_] -cne $after[$_] })
$accepted=$exitCode -ne 0 -and $changed.Count -eq 0
$proof=[ordered]@{ ref=$env:GITHUB_SHA; newSetup=(Hash $NewSetup); oldSetup=(Hash $old); newSetupExit=$exitCode; before=$before; after=$after; changed=$changed; failureWasAtomic=$accepted }
$proof | ConvertTo-Json -Depth 6 | Tee-Object evidence/lock.json
if (!$accepted) { throw "Locked uninstaller: return code $exitCode; changed fields: $($changed -join ', ')" }
