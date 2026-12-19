[CmdletBinding()]
param([ValidateSet('oldest-clean', 'oldest-locked', 'oldest-modified')][string]$Mode)
$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {throw 'Expected isolated Windows CI'}
$old=Join-Path $env:RUNNER_TEMP 'Run-Preview-Setup-0.2.0-x64.exe'
$version=(Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"(\d+\.\d+\.\d+)"').Matches[0].Groups[1].Value
$new=(Resolve-Path "dist/packages/Run-Preview-Setup-$version-x64.exe").Path
$built=(Get-FileHash 'target/release/Run.exe').Hash
$dir=Join-Path $env:LOCALAPPDATA 'Programs\native\Run Preview'
$key='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\native.Run.Preview_is1'
$otherKey='HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\native.Run_is1'
$otherDir=Join-Path $env:LOCALAPPDATA 'Programs\native\Run'
$exe=Join-Path $dir 'Run.exe'
$un=Join-Path $dir 'Uninstall.exe'
$marker=Join-Path $env:LOCALAPPDATA 'native\components\native.run.path'
$off=Join-Path $env:LOCALAPPDATA 'native\components\native.run.off'
$link=Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\native.\Run Preview.lnk'
$keep=Join-Path $dir 'local-user-data.txt'
$e=[ordered]@{ ref=$env:GITHUB_SHA; lane=$Mode; candidateSha=(Get-FileHash $new).Hash; passed=$false }
New-Item evidence -Type Directory -Force | Out-Null
function Proof { $e|ConvertTo-Json -Depth 6 | Tee-Object "evidence/$Mode.json" }
function Exec($file,$a) {
 $p=Start-Process $file -ArgumentList $a -PassThru
 try { $null=$p.Handle; if (!$p.WaitForExit(90000)) { $p.Kill(); throw 'Setup timeout' }; return $p.ExitCode } finally { $p.Dispose() }
}
function Snapshot {
 $snap=[ordered]@{}
 foreach($f in (Get-ChildItem -LiteralPath $dir -File -Recurse -Force | Sort-Object FullName)) {
   $snap["file:$($f.FullName.Substring($dir.Length))"]=(Get-FileHash -LiteralPath $f.FullName).Hash
 }
 $arp=Get-Item $key
 foreach ($n in ($arp.GetValueNames()|Sort-Object)) { $snap["arp:$n"]=@($arp.GetValueKind($n).ToString(),$arp.GetValue($n)) }
 foreach ($p in @($marker,$off,$link)) { $snap[$p]=(Get-FileHash -LiteralPath $p).Hash }
 $snap | ConvertTo-Json -Depth 6 -Compress
}
try {
 if ((Test-Path $dir) -or (Test-Path $key) -or (Test-Path $otherKey) -or (Test-Path $otherDir) -or (Test-Path $marker) -or (Test-Path $off) -or (Test-Path $link)) { throw 'Not an empty runner profile' }
 Invoke-WebRequest 'https://github.com/native-rs/run/releases/download/v0.2.0/Run-Preview-Setup-0.2.0-x64.exe' -OutFile $old
 $e.oldSha=(Get-FileHash $old).Hash
 if ($e.oldSha -ne 'f1175b841e39b190cdc14f0158a590db3af989a3b16ec1cdf8cc7917ecf9bcad' -or (Get-Item $old).Length -ne 29985042) { throw 'Wrong public v0.2.0 NSIS installer' }
 if ((Exec $old '/S') -ne 0 -or (Get-ItemProperty $key).DisplayVersion -ne '0.2.0' -or [IO.File]::ReadAllText($marker) -ine $exe) { throw 'Old public package did not install as expected' }
 $originalLink=(Get-FileHash -LiteralPath $link).Hash
 [IO.File]::WriteAllText($off,'')
 [IO.File]::WriteAllText($keep,'leave my file alone')
 if ($Mode -ne 'oldest-clean') {
    $guard=$null; $notice=Join-Path $dir 'gpui-apache.txt'
    if ($Mode -eq 'oldest-locked') { $guard=[IO.File]::Open($un,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::Read) }
    else { $original=[IO.File]::ReadAllBytes($notice); [IO.File]::AppendAllText($notice,'local edit') }
    try {
      $before=Snapshot
      $e.refusalExit=Exec $new '/silent'
      $e.refusalLeftTreeAndArpUnchanged=($before -ceq (Snapshot))
      if ($e.refusalExit -eq 0 -or !$e.refusalLeftTreeAndArpUnchanged) { throw 'Unowned or locked historical files were not preserved' }
    } finally { if ($null -ne $guard) {$guard.Dispose()} }
    if ($Mode -eq 'oldest-modified') { [IO.File]::WriteAllBytes($notice,$original) }
 }
 $e.upgradeExit=Exec $new '/silent'
 $arp=Get-ItemProperty $key
 $e.target=$arp.DisplayVersion
 $e.sameFolder=($arp.InstallLocation -ieq $dir -and !(Test-Path $otherDir) -and !(Test-Path $otherKey))
 $e.shortcutPreserved=((Get-FileHash -LiteralPath $link).Hash -eq $originalLink -and (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -ieq $exe)
 $e.preserved=([IO.File]::ReadAllText($keep) -ceq 'leave my file alone' -and (Test-Path $off) -and [IO.File]::ReadAllText($marker) -ieq $exe)
 $e.exactPayload=((Get-FileHash $exe).Hash -eq $built)
 if ($e.upgradeExit -ne 0 -or $arp.DisplayVersion -ne $version -or !$e.sameFolder -or !$e.shortcutPreserved -or !$e.preserved -or !$e.exactPayload) { throw 'Historical upgrade failed or lost its existing identity' }
 Start-Process $link
 $deadline=[DateTime]::UtcNow.AddSeconds(25); $app=$null
 do {Start-Sleep -Milliseconds 250; $app=Get-Process Run -ErrorAction SilentlyContinue|Where-Object {$_.Path -ieq $exe -and $_.MainWindowHandle -ne 0} | Select-Object -First 1} until($null -ne $app -or [DateTime]::UtcNow -gt $deadline)
 if ($null -eq $app -or !$app.Responding -or $app.MainWindowTitle -ne 'native. / Run') { throw 'Historical shortcut did not start the new Run window' }
 [void]$app.CloseMainWindow(); if (!$app.WaitForExit(7000)) {$app.Kill();throw 'New launcher ignored normal close'}; $app.Dispose()
 if ((Exec $un '/silent') -ne 0 -or (Test-Path $exe) -or (Test-Path $key) -or (Test-Path $marker) -or (Test-Path $link) -or !(Test-Path $off) -or [IO.File]::ReadAllText($keep) -cne 'leave my file alone') { throw 'Final removal did not preserve user files and preferences' }
 $e.passed=$true; Proof
} catch {$e.failure=$_.Exception.Message; Proof; throw}
