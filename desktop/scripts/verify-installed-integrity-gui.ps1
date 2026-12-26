param([Parameter(Mandatory=$true)][string]$Root)
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -cne 'true'){throw 'Disposable CI only'}
$env:FREEFALL_CI_LOOPBACK_GUARD='1'
$rootPath=(Resolve-Path -LiteralPath $Root).Path
$tool=(Resolve-Path 'desktop/windows-service-probe/uia-driver.ps1').Path
$audit=(Resolve-Path 'desktop/scripts/verify-installed-integrity-layout.py').Path
$actual=Join-Path $rootPath 'Freefall Install Fixture'
$fixtureHome=Join-Path $rootPath 'fixture-home'
New-Item -ItemType Directory -Force $fixtureHome | Out-Null
$appEnv=@{
  HOME=$fixtureHome
  USERPROFILE=$fixtureHome
  XDG_CONFIG_HOME=(Join-Path $fixtureHome 'config')
  XDG_DATA_HOME=(Join-Path $fixtureHome 'data')
  XDG_CACHE_HOME=(Join-Path $fixtureHome 'cache')
  XDG_STATE_HOME=(Join-Path $fixtureHome 'state')
  APPDATA=(Join-Path $fixtureHome 'appdata')
  LOCALAPPDATA=(Join-Path $fixtureHome 'localappdata')
}
foreach($dir in $appEnv.Values){New-Item -ItemType Directory -Force $dir | Out-Null}
$reasonText=[ordered]@{
  elevated_token='Freefall is running as administrator. Close it completely and reopen from Start without administrator rights.'
  runtime_integrity='Desktop runtime integrity could not be verified. Reinstall the verified build.'
  runtime_missing='The required desktop runtime is missing. Reinstall the verified build.'
  unsupported_build='This build does not support whole-desktop background control.'
  probe_launch_failed='The desktop readiness check could not start. Close Freefall and reopen it normally.'
  probe_timeout='The desktop readiness check timed out. Use Refresh in Diagnostics to retry.'
  probe_invalid='The desktop readiness check returned an invalid result. Reinstall the verified build if it persists.'
  windows_initialization_failed='Windows desktop initialization failed. Close Freefall and reopen it from Start.'
  desktop_station_unavailable='The interactive Windows desktop is unavailable. Open Freefall in your signed-in desktop session.'
  desktop_locked_or_secure='The desktop is locked or protected. Unlock Windows, return to your desktop, then refresh.'
  token_unverified='Freefall could not verify its Windows session identity. Close it and reopen normally.'
  uiaccess_token='Freefall was started with special UI access rights. Close it completely and reopen normally from Start.'
  session_unavailable='The current Windows user session could not be verified. Open Freefall in your signed-in desktop session.'
  integrity_unsupported='The Windows privilege level is not supported. Close Freefall and reopen normally from Start.'
  capture_initialization_failed='Windows screen capture could not be initialized. Return to your local desktop and refresh.'
  display_count_unsupported='Whole-desktop background control requires exactly one active display. Set Windows to one display, then refresh.'
  capture_geometry_unavailable='Screen dimensions could not be verified. Check your Windows display settings, then refresh.'
  ready='Screen and application contents may be shared with the selected model.'
}
function Stop-OwnedApp([string]$exe) {
  $expected=[IO.Path]::GetFullPath($exe)
  foreach($p in @(Get-Process -Name 'freefall-desktop' -ErrorAction SilentlyContinue)){
    if($p.Path -and $p.Path -ieq $expected){Stop-Process -Id $p.Id -Force; [void]$p.WaitForExit(10000)}
  }
}
function Install([string]$installer) {
  Stop-OwnedApp (Join-Path $actual 'freefall-desktop.exe')
  $p=Start-Process -FilePath $installer -ArgumentList ('/S /D='+$actual) -PassThru
  if(!$p.WaitForExit(120000)){if($p.Path -ieq $installer){Stop-Process -Id $p.Id -Force};throw 'Owned installer timeout'}
  if($p.ExitCode -ne 0){throw ('Owned installer exit '+$p.ExitCode)}
  if(!(Test-Path -LiteralPath (Join-Path $actual 'freefall-desktop.exe') -PathType Leaf)){throw 'Installer did not create exact fixture app'}
}
function Uninstall {
  Stop-OwnedApp (Join-Path $actual 'freefall-desktop.exe')
  $u=Join-Path $actual 'uninstall.exe'
  if(!(Test-Path -LiteralPath $u -PathType Leaf)){throw 'Exact fixture uninstaller missing'}
  $p=Start-Process -FilePath $u -ArgumentList '/S' -PassThru
  if(!$p.WaitForExit(120000)){throw 'Owned uninstaller timeout'}
  if($p.ExitCode -ne 0){throw ('Owned uninstaller exit '+$p.ExitCode)}
  $deadline=(Get-Date).AddSeconds(30)
  while((Test-Path -LiteralPath (Join-Path $actual 'freefall-desktop.exe')) -and (Get-Date) -lt $deadline){Start-Sleep -Seconds 1}
  if(Test-Path -LiteralPath (Join-Path $actual 'freefall-desktop.exe')){throw 'Owned uninstaller did not remove prior app'}
}
function Inspect([string]$label,[string]$expected) {
  try {
    $out=& python $audit $expected $actual
    if($LASTEXITCODE -ne 0){throw 'Independent installed layout verifier failed'}
    $r=$out|ConvertFrom-Json
    Write-Host ('INSTALLED_LAYOUT '+$label+' '+($r|ConvertTo-Json -Compress -Depth 4))
    return $r
  } catch {
    Write-Host ('INSTALLED_LAYOUT '+$label+' audit_unavailable')
    return [pscustomobject]@{ok=$false}
  }
}
function Status([string]$label) {
  $exe=Join-Path $actual 'freefall-desktop.exe'; Stop-OwnedApp $exe
  $saved=@{}
  try{
    foreach($key in $appEnv.Keys){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$appEnv[$key],'Process')}
    $p=Start-Process -FilePath $exe -WorkingDirectory $actual -PassThru
  }finally{foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}}
  $actualPid=$p.Id
  try {
    $deadline=(Get-Date).AddSeconds(90)
    $diagnostics=$false
    while((Get-Date) -lt $deadline) {
      if($p.HasExited){Write-Host ('ACTUAL_SHELL '+$label+' exited');return 'app_exited'}
      try{
        $snap=& powershell.exe -NoProfile -File $tool -TargetPid $actualPid -Operation snapshot 2>$null
        if($LASTEXITCODE -ne 0){Start-Sleep -Seconds 2;continue}
        $ui=$snap|ConvertFrom-Json
        foreach($key in $reasonText.Keys){
          if(@($ui.controls|Where-Object {$_.Name -and $_.Name.Contains($reasonText[$key])}).Count -gt 0){
            Write-Host ('ACTUAL_SHELL '+$label+' '+$key)
            return [string]$key
          }
        }
        if($label -ceq 'prior-installed' -and @($ui.controls|Where-Object {$_.Name -and $_.Name.Contains('Whole-desktop background control is not available on this system. No task can start.')}).Count -gt 0){Write-Host 'ACTUAL_SHELL prior-installed prior_generic_unavailable';return 'prior_generic_unavailable'}
        if(!$diagnostics -and @($ui.controls|Where-Object {$_.Name -ceq 'Diagnostics' -and $_.Type -eq 'Button' -and $_.Enabled}).Count -eq 1){
          $null=& powershell.exe -NoProfile -File $tool -TargetPid $actualPid -Operation click -Name 'Diagnostics' -Type 'Button' 2>$null
          $diagnostics=$LASTEXITCODE -eq 0
        }
      } catch{}
      Start-Sleep -Seconds 2
    }
    Write-Host ('ACTUAL_SHELL '+$label+' status_not_observed')
    return 'status_not_observed'
  } finally {Stop-OwnedApp $exe}
}
function Expected([string]$id) {
  $base=Join-Path $rootPath ($id+'-extract')
  $apps=@(Get-ChildItem -LiteralPath $base -Recurse -File -Filter 'freefall-desktop.exe')
  if($apps.Count -ne 1){throw 'Exact extracted app missing'}
  return $apps[0].Directory.FullName
}
$oldExpected=Expected 'old'
$newExpected=Expected 'new'
$oldInstaller=Join-Path $rootPath 'old.exe'
$newInstaller=Join-Path $rootPath 'new.exe'
$results=@()
try{
  Install $newInstaller
  $cleanBefore=Inspect 'clean-before-launch' $newExpected
  $cleanStatus=Status 'clean-installed'
  $cleanAfter=Inspect 'clean-after-launch' $newExpected
  $results+=,[pscustomobject]@{phase='clean';before=$cleanBefore.ok;after=$cleanAfter.ok;native=$cleanStatus}
  Uninstall
  Install $oldInstaller
  $oldBefore=Inspect 'prior-before-upgrade' $oldExpected
  $oldStatus=Status 'prior-installed'
  Install $newInstaller
  $upgradeBefore=Inspect 'upgrade-before-launch' $newExpected
  $upgradeStatus=Status 'upgraded-installed'
  $upgradeAfter=Inspect 'upgrade-after-launch' $newExpected
  $results+=,[pscustomobject]@{phase='upgrade';prior=$oldBefore.ok;priorNative=$oldStatus;before=$upgradeBefore.ok;after=$upgradeAfter.ok;native=$upgradeStatus}
  Write-Host ('INSTALLED_INTEGRITY_RESULTS '+($results|ConvertTo-Json -Compress -Depth 4))
  $good=@('ready','elevated_token','desktop_station_unavailable','desktop_locked_or_secure','token_unverified','uiaccess_token','session_unavailable','integrity_unsupported','capture_initialization_failed','display_count_unsupported','capture_geometry_unavailable','windows_initialization_failed')
  if(!$cleanBefore.ok -or !$cleanAfter.ok -or !$oldBefore.ok -or !$upgradeBefore.ok -or !$upgradeAfter.ok -or $cleanStatus -notin $good -or $upgradeStatus -notin $good){throw 'Installed-layout or actual shell integrity diagnostic failed; retain exact receipts'}
}finally{
  Stop-OwnedApp (Join-Path $actual 'freefall-desktop.exe')
  if(Test-Path -LiteralPath (Join-Path $actual 'uninstall.exe') -PathType Leaf){Uninstall}
}
