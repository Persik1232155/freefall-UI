param([Parameter(Mandatory=$true)][string]$Root,[Parameter(Mandatory=$true)][string]$OldInstaller,[Parameter(Mandatory=$true)][string]$NewInstaller,[Parameter(Mandatory=$true)][string]$OldExpected,[Parameter(Mandatory=$true)][string]$NewExpected)
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -cne 'true'){throw 'Disposable CI only'}
$env:FREEFALL_CI_LOOPBACK_GUARD='1'
$rootPath=(Resolve-Path -LiteralPath $Root).Path
$tool=(Resolve-Path 'desktop/windows-service-probe/uia-driver.ps1').Path
$audit=(Resolve-Path 'desktop/scripts/verify-versioned-windows-layout.py').Path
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
  WEBVIEW2_USER_DATA_FOLDER=(Join-Path $fixtureHome 'webview')
}
foreach($dir in $appEnv.Values){New-Item -ItemType Directory -Force $dir | Out-Null}
$fields=@{}
foreach($line in Get-Content -LiteralPath (Join-Path $NewExpected 'resources/core/CORE-BUILD.txt')){$colon=$line.IndexOf(': ');if($colon -gt 0){$fields[$line.Substring(0,$colon)]=$line.Substring($colon+2)}}
$leaf=$fields['Windows core resource']
if($leaf -cnotmatch '^w-[a-f0-9]{12}$' -or $leaf -cne ('w-'+$fields['Windows core tree SHA-256'].Substring(0,12))){throw 'Exact new runtime identity missing'}
$budget=[int]$fields['Windows installer maximum path units']
if($budget -lt 40 -or $actual.Length -gt $budget){throw 'Normal-length fixture root exceeds exact install budget'}
Write-Host ('INSTALL_PATH_BUDGET root_units='+$actual.Length+' maximum='+$budget+' longest_file='+$fields['Windows installer longest resource file units']+' longest_directory='+$fields['Windows installer longest resource directory units'])
$core=Join-Path $actual ('resources/core/'+$leaf)
$oldCore=Join-Path $actual 'resources/core/windows'
$expectedDll='runtime/brain/python/Lib/site-packages/pywin32_system32/pywintypes313.dll'
$startTime=Get-Date
$reasonText=[ordered]@{
  elevated_token='Freefall is running as administrator. Close it completely and reopen from Start without administrator rights.'
  runtime_reparse='The runtime contains a redirected or cloud-linked path. Reinstall in an ordinary local folder.'
  runtime_unexpected_files='The runtime contains unexpected files, possibly from an earlier installation. Reinstall the verified build cleanly.'
  runtime_file_count='The runtime file count is incorrect. Some required files may be missing. Reinstall the verified build.'
  runtime_hash_mismatch='Runtime files do not match the verified build. Reinstall the verified package.'
  runtime_inaccessible='The runtime cannot be read. Check normal user access to the local installation folder.'
  runtime_manifest_invalid='The bundled runtime manifest is invalid. Reinstall the verified build.'
  runtime_changed='A runtime file changed during verification. Close Freefall and retry after the installation has finished.'
  runtime_layout_invalid='The runtime folder layout is invalid. Reinstall the verified build in a normal local folder.'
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
$good=@('ready','elevated_token','desktop_station_unavailable','desktop_locked_or_secure','token_unverified','uiaccess_token','session_unavailable','integrity_unsupported','capture_initialization_failed','display_count_unsupported','capture_geometry_unavailable','windows_initialization_failed')
function Stop-OwnedApp {
  $expected=[IO.Path]::GetFullPath((Join-Path $actual 'freefall-desktop.exe'))
  foreach($p in @(Get-Process -Name 'freefall-desktop' -ErrorAction SilentlyContinue)){
    if($p.Path -and $p.Path -ieq $expected){Stop-Process -Id $p.Id -Force; [void]$p.WaitForExit(10000)}
  }
}
function Install([string]$installer,[string]$label,[bool]$expectFailure=$false) {
  Stop-OwnedApp
  $p=Start-Process -FilePath $installer -ArgumentList ('/S /D='+$actual) -PassThru
  if(!$p.WaitForExit(180000)){if($p.Path -ieq $installer){Stop-Process -Id $p.Id -Force};throw 'Owned installer timeout'}
  Write-Host ('INSTALLER_EXIT '+$label+' '+$p.ExitCode)
  if($expectFailure){if($p.ExitCode -ne 42){throw 'Installer did not report exact postinstall integrity refusal'};return}
  if($p.ExitCode -ne 0){
    if($installer -ieq $NewInstaller){
      try{Inspect ('refused-'+$label) $NewExpected}catch{Write-Host 'REFUSED_INSTALL_LAYOUT incomplete'}
      $exe=Join-Path $actual 'freefall-desktop.exe'
      if(Test-Path -LiteralPath $exe -PathType Leaf){
        $q=Start-Process -FilePath $exe -ArgumentList '--verify-installed-runtime' -WorkingDirectory $actual -PassThru
        if($q.WaitForExit(60000)){Write-Host ('REFUSED_INSTALL_NATIVE exit='+$q.ExitCode)}else{Stop-Process -Id $q.Id -Force;Write-Host 'REFUSED_INSTALL_NATIVE timeout'}
      }else{Write-Host 'REFUSED_INSTALL_NATIVE shell_missing'}
    }
    throw ('Owned installer exit '+$p.ExitCode)
  }
  if(!(Test-Path -LiteralPath (Join-Path $actual 'freefall-desktop.exe') -PathType Leaf)){throw 'Installer did not create exact fixture app'}
}
function Uninstall {
  Stop-OwnedApp
  $u=Join-Path $actual 'uninstall.exe'
  if(!(Test-Path -LiteralPath $u -PathType Leaf)){throw 'Exact fixture uninstaller missing'}
  $p=Start-Process -FilePath $u -ArgumentList '/S' -PassThru
  if(!$p.WaitForExit(120000)){throw 'Owned uninstaller wrapper timeout'}
  if($p.ExitCode -ne 0){throw ('Owned uninstaller exit '+$p.ExitCode)}
  $deadline=(Get-Date).AddSeconds(90)
  while(((Test-Path -LiteralPath (Join-Path $actual 'freefall-desktop.exe')) -or (Test-Path -LiteralPath $u)) -and (Get-Date) -lt $deadline){Start-Sleep -Milliseconds 250}
  if((Test-Path -LiteralPath (Join-Path $actual 'freefall-desktop.exe')) -or (Test-Path -LiteralPath $u)){throw 'Exact uninstaller did not complete'}
}
function Inspect([string]$label,[string]$expected) {
  $out=& python $audit $expected $actual
  if($LASTEXITCODE -ne 0){throw 'Independent installed layout verifier failed'}
  $r=$out|ConvertFrom-Json
  Write-Host ('INSTALLED_LAYOUT '+$label+' '+($r|ConvertTo-Json -Compress -Depth 4))
  if(!$r.ok){throw ('Installed exact payload mismatch '+$label)}
}
function NativeVerify([string]$label,[bool]$expectedOk,[int]$reasonCode=0) {
  $exe=Join-Path $actual 'freefall-desktop.exe'
  $p=Start-Process -FilePath $exe -ArgumentList '--verify-installed-runtime' -WorkingDirectory $actual -PassThru
  if(!$p.WaitForExit(60000)){Stop-Process -Id $p.Id -Force;throw 'Installed native verification timed out'}
  Write-Host ('INSTALLED_NATIVE_VERIFY '+$label+' exit='+$p.ExitCode)
  if(($expectedOk -and $p.ExitCode -ne 0) -or (!$expectedOk -and ($reasonCode -notin @(11,12,13,14,15,16,17,18,19) -or $p.ExitCode -ne $reasonCode))){throw ('Unexpected actual native integrity result '+$label)}
}
function Snapshot([int]$TargetPid) {
  $snap=& powershell.exe -NoProfile -File $tool -TargetPid $TargetPid -Operation snapshot 2>$null
  if($LASTEXITCODE -ne 0){return $null}
  try{return ($snap|ConvertFrom-Json)}catch{return $null}
}
function WaitText([int]$TargetPid,[string]$Text,[int]$Seconds=45) {
  $deadline=(Get-Date).AddSeconds($Seconds)
  while((Get-Date) -lt $deadline){
    $ui=Snapshot $TargetPid
    if($ui -and @($ui.controls|Where-Object {$_.Name -and $_.Name.Contains($Text)}).Count -gt 0){return $ui}
    Start-Sleep -Milliseconds 500
  }
  throw ('Actual UI expected static label unavailable: '+$Text)
}
function Click([int]$TargetPid,[string]$Name,[string]$Id='') {
  $deadline=(Get-Date).AddSeconds(30)
  while((Get-Date) -lt $deadline){
    $ui=Snapshot $TargetPid
    if(!$ui){Start-Sleep -Milliseconds 400;continue}
    $allExact=@($ui.controls|Where-Object {$_.Name -ceq $Name -or ($Id -and $_.Id -ceq $Id)})
    $matches=@($ui.controls|Where-Object {$_.Enabled -and $_.Name -ceq $Name -and (!$Id -or $_.Id -ceq $Id) -and $_.Type -in @('Button','Hyperlink','ListItem') -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
    $bounds=''
    $navIds=@{'Diagnostics'='nav-diagnostics';'Models & providers'='nav-models';'Assistant'='nav-assistant';'Verify'='check-integrity';'Copy report'='copy-diagnostics'}
    if($navIds.ContainsKey($Name) -and $Id -ceq $navIds[$Name]){
      $rectangles=@($matches|ForEach-Object {$_.Bounds -join ','}|Sort-Object -Unique)
      if($matches.Count -gt 0 -and $rectangles.Count -eq 1){
        $bounds=$rectangles[0]
        Write-Host ('OWNED_NAV_CANDIDATES '+$Name+' id='+$Id+' count='+$matches.Count+' bounds='+$bounds)
        $matches=@($matches[0])
      }
    }
    if($matches.Count -ne 1){
      $safe=@($allExact|ForEach-Object {[pscustomobject]@{role=$_.Type;enabled=$_.Enabled;hasId=[bool]$_.Id;bounds=$_.Bounds}})
      Write-Host ('OWNED_UI_CANDIDATES '+$Name+' '+($safe|ConvertTo-Json -Compress -Depth 3))
      Start-Sleep -Milliseconds 400;continue
    }
    $target=$matches[0]
    $args=@('-NoProfile','-File',$tool,'-TargetPid',$TargetPid,'-Operation','click','-Name',$target.Name,'-Type',$target.Type)
    if($Id){$args+=@('-AutomationId',$Id)}
    if($bounds){$args+=@('-ExactBounds',$bounds)}
    $reply=& powershell.exe @args 2>&1
    if($LASTEXITCODE -eq 0){
      $receipt=$reply|ConvertFrom-Json
      if(!$receipt.ok -or $receipt.name -cne $Name -or $receipt.type -cne $target.Type -or ($Id -and $receipt.id -cne $Id)){throw ('Native action receipt mismatch '+$Name)}
      Write-Host ('OWNED_UI_ACTION '+$Name+' role='+$receipt.type+' method='+$receipt.method+' bounds='+($receipt.bounds -join ','))
      return
    }
    $static=($reply|Out-String)
    $category='other'
    if($static -match 'Expected unique enabled visible'){$category='element_not_unique'}
    elseif($static -match 'Expected one visible Freefall main native window'){$category='window_not_unique'}
    elseif($static -match 'No supported native action pattern'){$category='action_pattern_unavailable'}
    elseif($static -match 'Only exact observed owned navigation control bounds'){$category='bounds_unverified'}
    elseif($static -match 'Exact owned navigation controls disagreed'){$category='exact_rect_changed'}
    elseif($static -match 'Exact navigation rectangle is not visible'){$category='exact_rect_not_visible'}
    elseif($static -match 'Exact owned UIA hit inspection failed'){$category='uia_hit_inspection_failed'}
    elseif($static -match 'Exact owned navigation hit rejected physical=(window_not_visible|foreground_not_owned|window_bounds_unavailable|point_outside_window|point_not_owned_window|pointer_unavailable|ready) runtime=(True|False) id=(True|False) name=(True|False) enabled=(True|False) visible=(True|False) work=(True|False) depth=(\d{1,2})'){$category='exact_hit_unverified';Write-Host ('OWNED_UI_HIT_STATIC '+$Matches[0])}
    elseif($static -match 'Exact owned navigation physical point recheck failed'){$category='physical_recheck_failed'}
    elseif($static -match 'Physical fallback'){$category='physical_hit_unverified'}
    Write-Host ('OWNED_UI_CLICK_REJECTED '+$Name+' role='+$target.Type+' bounds='+($target.Bounds -join ',')+' category='+$category)
    Start-Sleep -Milliseconds 400
  }
  throw ('Actual UI click failed: '+$Name)
}
function RevealVerify([int]$TargetPid) {
  $ui=Snapshot $TargetPid
  if(!$ui){throw 'Exact owned Verify scroll snapshot unavailable'}
  $c=@($ui.controls|Where-Object {$_.Enabled -and $_.Name -ceq 'Verify' -and $_.Type -ceq 'Button' -and $_.Id -ceq 'check-integrity' -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  if($c.Count -ne 1){throw 'Exact owned Verify scroll candidate unavailable'}
  $observed=$c[0].Bounds -join ','
  $reply=& powershell.exe -NoProfile -File $tool -TargetPid $TargetPid -Operation scroll-verify -Name 'Verify' -Type Button -AutomationId 'check-integrity' -ExactBounds $observed 2>&1
  if($LASTEXITCODE -ne 0){
    $static=$reply|Out-String
    if($static -match 'Exact owned Verify scroll hit rejected physical=(window_not_visible|foreground_not_owned|window_bounds_unavailable|point_outside_window|point_not_owned_window|pointer_unavailable|ready) runtime=(True|False) id=(True|False) name=(True|False) enabled=(True|False) visible=(True|False) work=(True|False) depth=(\d{1,2})'){Write-Host ('OWNED_VERIFY_SCROLL_REJECTED '+$Matches[0])}
    elseif($static -match 'Exact owned Verify (scroll (window changed|root changed|target changed|ancestry not verified|foreground mismatch|ancestor not unique|ancestor changed|viewport invalid|cannot resolve inside viewport hit|target not unique|item operation failed|pattern operation failed|did not move toward viewport)|runtime identity unavailable)'){Write-Host ('OWNED_VERIFY_SCROLL_REJECTED '+$Matches[0])}
    else{Write-Host 'OWNED_VERIFY_SCROLL_REJECTED category=unclassified'}
    throw 'Exact owned Verify scroll was not verified'
  }
  $r=$reply|ConvertFrom-Json
  if(!$r.ok -or $r.operation -cne 'scroll-verify' -or $r.name -cne 'Verify' -or $r.id -cne 'check-integrity' -or $r.type -cne 'Button' -or $r.method -cnotin @('AlreadyVisible','ScrollItem','ScrollItemThenOwnedScrollPattern','OwnedScrollPattern') -or $r.oldBounds -cne $observed -or !$r.runtimeMatched -or !$r.rootMatched -or @($r.bounds).Count -ne 4 -or $r.bounds[2] -lt 2 -or $r.bounds[3] -lt 2){throw 'Exact owned Verify scroll receipt mismatch'}
  Write-Host ('OWNED_VERIFY_SCROLL method='+$r.method+' old='+$observed+' fresh='+($r.bounds -join ','))
  return $r
}
function ReadIntegrityReceipt([int]$TargetPid) {
  $sentinel='FREEFALL_NATIVE_RECEIPT_'+[guid]::NewGuid().ToString('N')
  Set-Clipboard -Value $sentinel -ErrorAction Stop
  if((Get-Clipboard -Raw -ErrorAction Stop) -cne $sentinel){throw 'Could not establish exact synthetic clipboard sentinel'}
  Click $TargetPid 'Copy report' 'copy-diagnostics'
  $deadline=(Get-Date).AddSeconds(15)
  $lastInvalid=$null
  while((Get-Date) -lt $deadline){
    try{$raw=Get-Clipboard -Raw -ErrorAction Stop}catch{$lastInvalid='Fresh sanitized diagnostics report invalid';Start-Sleep -Milliseconds 250;continue}
    if($raw -cne $sentinel){
      if($null -eq $raw -or $raw -isnot [string]){$lastInvalid='Fresh sanitized diagnostics report invalid';Start-Sleep -Milliseconds 250;continue}
      if($raw.Length -gt 16384){throw 'Fresh sanitized diagnostics report invalid'}
      $lines=@($raw -split '\r?\n')
      if($lines.Count -lt 3 -or $lines[0] -cne 'Freefall Desktop 0.5.8'){$lastInvalid='Fresh sanitized diagnostics report identity mismatch';Start-Sleep -Milliseconds 250;continue}
      $states=@($lines|Where-Object {$_.StartsWith('Integrity: ',[StringComparison]::Ordinal)})
      $reasons=@($lines|Where-Object {$_.StartsWith('Integrity reason: ',[StringComparison]::Ordinal)})
      if($states.Count -gt 1 -or $reasons.Count -gt 1){throw 'Fresh diagnostics integrity receipt ambiguous'}
      if($states.Count -ne 1 -or $reasons.Count -ne 1){$lastInvalid='Fresh diagnostics integrity receipt ambiguous';Start-Sleep -Milliseconds 250;continue}
      $state=$states[0].Substring(11)
      $code=$reasons[0].Substring(18)
      if($state -cnotin @('not checked','checking','verified','failed') -or $code -cnotin @('unknown','verified','runtime_reparse','runtime_unexpected_files','runtime_file_count','runtime_hash_mismatch','runtime_inaccessible','runtime_manifest_invalid','runtime_changed','runtime_layout_invalid')){throw 'Fresh diagnostics integrity receipt invalid'}
      if($lastInvalid){Write-Host ('ACTUAL_DIAGNOSTICS_CLIPBOARD_TRANSIENT_RECOVERED category='+$lastInvalid)}
      return [pscustomobject]@{state=$state;code=$code}
    }
    Start-Sleep -Milliseconds 250
  }
  if($lastInvalid){throw $lastInvalid}
  throw 'Fresh sanitized diagnostics report was not copied'
}
function TypeField([int]$TargetPid,[string]$Name,[string]$Id,[string]$Value){
  $null=& powershell.exe -NoProfile -File $tool -TargetPid $TargetPid -Operation type -Name $Name -Type Edit -AutomationId $Id -Value $Value 2>$null
  if($LASTEXITCODE -ne 0){throw ('Actual UI field input failed: '+$Name)}
}
function ActualUI([string]$label,[string]$expectedReason='',[bool]$model=$false) {
  Stop-OwnedApp
  $exe=Join-Path $actual 'freefall-desktop.exe'
  if(Test-Path -LiteralPath $appEnv.WEBVIEW2_USER_DATA_FOLDER){Remove-Item -LiteralPath $appEnv.WEBVIEW2_USER_DATA_FOLDER -Recurse -Force}
  $saved=@{}
  try{
    foreach($key in $appEnv.Keys){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$appEnv[$key],'Process')}
    $p=Start-Process -FilePath $exe -WorkingDirectory $actual -PassThru
  }finally{foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}}
  $targetPid=$p.Id
  $priorClipboard=$null
  $restoreClipboard=$false
  try{
    $null=WaitText $targetPid 'Diagnostics' 75
    Click $targetPid 'Diagnostics' 'nav-diagnostics'
    $null=WaitText $targetPid 'System check'
    $reason=$null
    $deadline=(Get-Date).AddSeconds(60)
    while(!$reason -and (Get-Date) -lt $deadline){
      $ui=Snapshot $targetPid
      if($ui){foreach($key in $reasonText.Keys){if(@($ui.controls|Where-Object {$_.Name -and $_.Name.Contains($reasonText[$key])}).Count -gt 0){$reason=$key;break}}}
      if(!$reason){Start-Sleep -Milliseconds 500}
    }
    if(!$reason){throw 'Actual installed native readiness reason not observed'}
    Write-Host ('ACTUAL_SHELL '+$label+' '+$reason)
    if($expectedReason){if($reason -cne $expectedReason){throw ('Actual native integrity reason mismatch '+$label)}}
    elseif($reason -notin $good){throw ('Actual shell runtime readiness failed before ordinary gate '+$reason)}
    $priorClipboard=Get-Clipboard -Raw -ErrorAction Stop
    $restoreClipboard=$true
    $before=ReadIntegrityReceipt $targetPid
    if($before.state -cne 'not checked' -or $before.code -cne 'unknown'){throw 'Actual integrity check was not initially unchecked'}
    Write-Host ('ACTUAL_DIAGNOSTICS_BEFORE '+$label+' not_checked')
    $null=RevealVerify $targetPid
    Click $targetPid 'Verify' 'check-integrity'
    $expectedState=if($expectedReason){'failed'}else{'verified'}
    $expectedCode=if($expectedReason){$expectedReason}else{'verified'}
    $deadline=(Get-Date).AddSeconds(90)
    $completed=$false
    for($attempt=0;$attempt -lt 5 -and (Get-Date) -lt $deadline;$attempt++){
      $receipt=ReadIntegrityReceipt $targetPid
      if($receipt.state -cin @('verified','failed')){
        if($receipt.state -cne $expectedState -or $receipt.code -cne $expectedCode){throw 'Actual diagnostics integrity result mismatch'}
        $completed=$true;break
      }
      if($receipt.code -cne 'unknown'){throw 'Actual pending diagnostics integrity receipt invalid'}
      Start-Sleep -Milliseconds 500
    }
    if(!$completed){throw 'Actual integrity check did not reach a verified terminal receipt'}
    Write-Host ('ACTUAL_DIAGNOSTICS_VERIFY '+$label+' state='+$expectedState+' code='+$expectedCode)
    if($model){
      Click $targetPid 'Models & providers' 'nav-models'
      $null=WaitText $targetPid 'Find a provider'
      TypeField $targetPid 'Find a provider' 'provider-search' 'OpenAI compatible'
      $null=WaitText $targetPid 'OpenAI compatible'
      Click $targetPid 'OpenAI compatible'
      $null=WaitText $targetPid 'Model ID'
      TypeField $targetPid 'Model ID' 'provider-model' 'fixture-integrity-only'
      TypeField $targetPid 'API endpoint' 'provider-url' 'http://127.0.0.1:1/v1'
      Click $targetPid 'Save & select' 'save-provider'
      $null=WaitText $targetPid 'Selected. The engine will use this configuration on the next task.'
      Click $targetPid 'Assistant' 'nav-assistant'
      $null=WaitText $targetPid 'fixture-integrity-only'
      TypeField $targetPid 'Your task' 'prompt' 'Synthetic readiness fixture. Do not perform any action.'
      $ui=WaitText $targetPid 'Start'
      $start=@($ui.controls|Where-Object {$_.Id -ceq 'start-task'})
      if($start.Count -ne 1){throw 'Actual Start control not independently identified'}
      if($reason -cne 'ready'){
        if($start[0].Enabled){throw 'Start enabled despite unavailable desktop readiness'}
        Write-Host 'ACTUAL_MODEL_SELECTION PASS; ACTUAL_START_FAIL_CLOSED PASS; active consent/Stop not run on unavailable ordinary desktop'
      }else{
        if(!$start[0].Enabled){throw 'Ready model Start unexpectedly disabled'}
        Click $targetPid 'Start' 'start-task'
        $null=WaitText $targetPid 'Start task?'
        Click $targetPid 'Start task' 'dialog-confirm'
        $null=WaitText $targetPid 'Desktop control consent' 45
        Click $targetPid 'Cancel'
        $null=WaitText $targetPid 'Task failed' 45
        Write-Host 'ACTUAL_MODEL_SELECTION PASS; ACTUAL_DESKTOP_CONSENT_DENIED PASS; no screen approval or inference'
      }
    }
  }finally{
    try{Stop-OwnedApp}finally{if($restoreClipboard){Set-Clipboard -Value ([string]$priorClipboard) -ErrorAction Stop}}
  }
}
$script:UiFailures=0
function RecordUI([string]$label,[string]$reason='',[bool]$model=$false){
  try{ActualUI $label $reason $model}
  catch{
    $script:UiFailures++
    Write-Host ('ACTUAL_UI_GATE_FAILED '+$label+' category=owned_ui_verification')
  }
}
try{
  $overlong=Join-Path $rootPath ('overlong-'+('x'*($budget+10-$rootPath.Length)))
  if($overlong.Length -le $budget){throw 'Overlong fixture not grounded in exact budget'}
  $q=Start-Process -FilePath $NewInstaller -ArgumentList ('/S /D='+$overlong) -PassThru
  if(!$q.WaitForExit(60000)){Stop-Process -Id $q.Id -Force;throw 'Overlong path refusal timeout'}
  Write-Host ('INSTALLER_OVERLONG root_units='+$overlong.Length+' budget='+$budget+' exit='+$q.ExitCode)
  if($q.ExitCode -ne 43 -or (Test-Path -LiteralPath (Join-Path $overlong 'freefall-desktop.exe')) -or (Test-Path -LiteralPath (Join-Path $overlong 'resources/core'))){throw 'Overlong folder was not refused before payload copy'}
  Install $NewInstaller 'clean'
  Inspect 'clean-before' $NewExpected
  NativeVerify 'clean' $true
  RecordUI 'clean'
  Inspect 'clean-after' $NewExpected
  Uninstall
  Install $OldInstaller 'prior-before-uninstall-race'
  try{Inspect 'prior-before-uninstall-race' $OldExpected}catch{Write-Host 'PRIOR_LAYOUT_INCOMPLETE continuing trusted new installer verification'}
  Stop-OwnedApp
  $priorUninstaller=Join-Path $actual 'uninstall.exe'
  $oldDll=Join-Path $oldCore $expectedDll
  $watch=[Diagnostics.Stopwatch]::StartNew()
  $prior=Start-Process -FilePath $priorUninstaller -ArgumentList '/S' -PassThru
  while((Test-Path -LiteralPath (Join-Path $actual 'freefall-desktop.exe')) -and $watch.Elapsed.TotalSeconds -lt 90){Start-Sleep -Milliseconds 25}
  if(Test-Path -LiteralPath (Join-Path $actual 'freefall-desktop.exe')){throw 'Observed prior uninstall did not remove exact old shell'}
  $dllStill=Test-Path -LiteralPath $oldDll
  $uninstallerStill=Test-Path -LiteralPath $priorUninstaller
  $wrapperExited=$prior.HasExited
  Write-Host ('OBSERVED_PRIOR_UNINSTALL main_removed_ms='+[int]$watch.Elapsed.TotalMilliseconds+' dll_still_present='+$dllStill+' uninstaller_still_present='+$uninstallerStill+' launcher_exited='+$wrapperExited)
  Install $NewInstaller 'install-during-prior-uninstall-completion'
  if(!$prior.HasExited){[void]$prior.WaitForExit(60000)}
  NativeVerify 'after-prior-uninstall-completion' $true
  Inspect 'after-prior-uninstall-completion' $NewExpected
  Uninstall
  Install $NewInstaller 'after-race-clean'
  NativeVerify 'after-race-clean' $true
  Inspect 'after-race-clean' $NewExpected
  $dll=Join-Path $core $expectedDll
  if(!(Test-Path -LiteralPath $dll -PathType Leaf)){throw 'Expected pywin32 DLL absent in clean new install'}
  $backup=Join-Path $rootPath 'held-pywintypes.dll'
  Move-Item -LiteralPath $dll -Destination $backup
  NativeVerify 'missing-dll' $false 13
  RecordUI 'missing-dll' 'runtime_file_count'
  Install $NewInstaller 'repair-missing-dll'
  if((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $backup -Algorithm SHA256).Hash){throw 'Trusted installer did not restore exact missing DLL'}
  NativeVerify 'repair-missing-dll' $true
  Inspect 'repair-missing-dll' $NewExpected
  $extra=Join-Path $core 'freefall-synthetic-extra.fixture'
  [IO.File]::WriteAllText($extra,'owned synthetic unexpected file')
  NativeVerify 'unexpected-file' $false 12
  RecordUI 'unexpected-file' 'runtime_unexpected_files'
  Install $NewInstaller 'reject-existing-extra' $true
  if(!(Test-Path -LiteralPath $extra -PathType Leaf)){throw 'Installer deleted an unowned unexpected file'}
  Remove-Item -LiteralPath $extra -Force
  Install $NewInstaller 'retry-after-exact-fixture-cleanup'
  NativeVerify 'retry-after-exact-fixture-cleanup' $true
  $module=Join-Path $core 'runtime/brain/python/Lib/site-packages/freefall/cli.py'
  $original=[IO.File]::ReadAllBytes($module)
  try {
    [IO.File]::AppendAllText($module,"`n# synthetic byte mismatch`n")
    NativeVerify 'hash-mismatch' $false 14
    RecordUI 'hash-mismatch' 'runtime_hash_mismatch'
  }finally{[IO.File]::WriteAllBytes($module,$original)}
  NativeVerify 'restored-exact-module' $true
  $target=Join-Path $rootPath 'junction-target';New-Item -ItemType Directory -Path $target|Out-Null
  $junction=Join-Path $core 'freefall-synthetic-junction'
  New-Item -ItemType Junction -Path $junction -Target $target|Out-Null
  try {
    NativeVerify 'reparse-point' $false 11
    RecordUI 'reparse-point' 'runtime_reparse'
  }finally{
    & cmd.exe /d /c rmdir "$junction"
    if($LASTEXITCODE){throw 'Exact fixture junction cleanup failed'}
  }
  NativeVerify 'restored-no-junction' $true
  Inspect 'after-tamper-regressions' $NewExpected
  Uninstall
  Install $OldInstaller 'prior-corrected'
  Inspect 'prior-corrected' $OldExpected
  $legacyExtra=Join-Path $oldCore 'freefall-legacy-stale.fixture'
  [IO.File]::WriteAllText($legacyExtra,'synthetic old runtime unrelated file')
  Install $NewInstaller 'upgrade-with-stale-legacy-runtime'
  NativeVerify 'upgraded-versioned-runtime' $true
  Inspect 'upgraded-versioned-runtime' $NewExpected
  if(!(Test-Path -LiteralPath $legacyExtra -PathType Leaf) -or [IO.File]::ReadAllText($legacyExtra) -cne 'synthetic old runtime unrelated file'){throw 'Unrelated legacy runtime file was not preserved'}
  RecordUI 'upgraded-versioned-runtime' '' $true
  Inspect 'upgrade-after-actual-ui' $NewExpected
  Write-Host 'PASS actual clean install, versioned upgrade, trusted missing-DLL repair, unexpected-file installer refusal, exact hash and reparse tamper refusal'
  $saved=@{}
  try{
    foreach($key in $appEnv.Keys){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$appEnv[$key],'Process')}
    & desktop/scripts/verify-windows-launcher.ps1 -App (Join-Path $actual 'freefall-desktop.exe') -FixtureRoot $rootPath
    if($LASTEXITCODE){throw 'Native command strip fixture returned error'}
  }catch{
    $script:UiFailures++
    Write-Host 'ACTUAL_UI_GATE_FAILED launcher category=owned_shortcut_or_control_verification'
    Write-Host ('ACTUAL_LAUNCHER_FAILURE_TYPE '+$_.Exception.GetType().Name)
  }finally{foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}}
  if($script:UiFailures -ne 0){throw ('Actual native Diagnostics/model UI tests failed count='+$script:UiFailures)}
  Write-Host 'PASS actual native Diagnostics, model selection and supported readiness gate'
}finally{
  Stop-OwnedApp
  if(Test-Path -LiteralPath (Join-Path $actual 'uninstall.exe') -PathType Leaf){Uninstall}
  try {
    $logName='Microsoft-Windows-Windows Defender/Operational'
    $log=Get-WinEvent -ListLog $logName -ErrorAction Stop
    if(!$log.IsEnabled){Write-Host 'DEFENDER_FIXTURE_MATCH log_disabled'}else{
      $errs=@()
      $events=@(Get-WinEvent -FilterHashtable @{LogName=$logName;StartTime=$startTime;Id=@(1116,1117,1118,1119)} -ErrorAction SilentlyContinue -ErrorVariable errs)
      if(@($errs|Where-Object {$_.FullyQualifiedErrorId -notmatch 'NoMatchingEventsFound'}).Count){Write-Host 'DEFENDER_FIXTURE_MATCH log_unavailable'}else{
        $defender=@($events|Where-Object {$_.Message -and $_.Message.Contains($rootPath)})
        Write-Host ('DEFENDER_FIXTURE_MATCH count='+$defender.Count)
      }
    }
  }catch{Write-Host 'DEFENDER_FIXTURE_MATCH log_unavailable'}
}
