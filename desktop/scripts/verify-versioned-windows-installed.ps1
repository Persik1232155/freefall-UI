param([Parameter(Mandatory=$true)][string]$Root,[Parameter(Mandatory=$true)][string]$OldInstaller,[Parameter(Mandatory=$true)][string]$NewInstaller,[Parameter(Mandatory=$true)][string]$OldExpected,[Parameter(Mandatory=$true)][string]$NewExpected)
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -cne 'true' -or $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_REPOSITORY -cne 'Persik1232155/freefall-UI' -or $env:GITHUB_REF -cne 'refs/heads/verify-windows-combined-next-cost-058'){throw 'Disposable exact Windows verification CI only'}
Remove-Item Env:GH_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:GITHUB_TOKEN -ErrorAction SilentlyContinue
$env:FREEFALL_CI_LOOPBACK_GUARD='1'
$rootPath=(Resolve-Path -LiteralPath $Root).Path
$tool=(Resolve-Path 'desktop/windows-service-probe/uia-driver.ps1').Path
$audit=(Resolve-Path 'desktop/scripts/verify-versioned-windows-layout.py').Path
$actual=Join-Path $rootPath 'Freefall Install Fixture'
$fixtureHome=Join-Path $rootPath 'fixture-home'
New-Item -ItemType Directory -Path $fixtureHome | Out-Null
$appEnv=@{
  HOME=$fixtureHome
  USERPROFILE=$fixtureHome
  XDG_CONFIG_HOME=(Join-Path $fixtureHome 'config')
  XDG_DATA_HOME=(Join-Path $fixtureHome 'data')
  XDG_CACHE_HOME=(Join-Path $fixtureHome 'cache')
  XDG_STATE_HOME=(Join-Path $fixtureHome 'state')
  APPDATA=(Join-Path $fixtureHome 'AppData/Roaming')
  LOCALAPPDATA=(Join-Path $fixtureHome 'AppData/Local')
  WEBVIEW2_USER_DATA_FOLDER=(Join-Path $fixtureHome 'webview')
}
foreach($dir in $appEnv.Values){New-Item -ItemType Directory -Force $dir | Out-Null}
$nativeProbe=Join-Path $rootPath 'owned-folder-preflight.ps1'
$nativeSource=Join-Path $rootPath 'owned-folder-preflight.cs'
$cs=@'
using System;
using System.Runtime.InteropServices;
public static class FixtureKnownFolder {
  [DllImport("shell32.dll", ExactSpelling=true)]
  static extern int SHGetKnownFolderPath(ref Guid id, uint flags, IntPtr token, out IntPtr value);
  [DllImport("ole32.dll", ExactSpelling=true)]
  static extern void CoTaskMemFree(IntPtr value);
  public static int Read(string name, out string path) {
    var id = new Guid(name); IntPtr value = IntPtr.Zero; path = null;
    try {
      int result = SHGetKnownFolderPath(ref id, 0, IntPtr.Zero, out value);
      if (result == 0 && value != IntPtr.Zero) path = Marshal.PtrToStringUni(value);
      return result;
    } finally { if (value != IntPtr.Zero) CoTaskMemFree(value); }
  }
}
'@
[IO.File]::WriteAllText($nativeSource,$cs,[Text.UTF8Encoding]::new($false))
try{
  Add-Type -Path $nativeSource -ErrorAction Stop
  $hostedProfilePath=$null
  $hr=[FixtureKnownFolder]::Read('5E6C858F-0E22-4760-9AFE-EA3317B67173',[ref]$hostedProfilePath)
  if($hr -ne 0 -or !$hostedProfilePath -or ![IO.Path]::IsPathFullyQualified($hostedProfilePath)){throw 'Invalid hosted baseline'}
  $hostedProfilePath=[IO.Path]::GetFullPath($hostedProfilePath).TrimEnd([char]92)
  foreach($relative in @('.opencode/bin/opencode.exe','.local/bin/opencode.exe','AppData/Roaming/npm/node_modules/@opencode/cli-windows-x64/bin/opencode.exe','AppData/Roaming/npm/node_modules/@opencode/cli/node_modules/@opencode/cli-windows-x64/bin/opencode.exe')){
    if(Test-Path -LiteralPath (Join-Path $hostedProfilePath $relative) -ErrorAction Stop){throw 'Unexpected fixed executable'}
  }
  $profileDigest=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($hostedProfilePath.ToUpperInvariant())))
  $hostedProfilePath=$null
}catch{throw 'Hosted Profile baseline or fixed executable metadata preflight rejected; no app launched'}
Write-Host 'PASS hosted Profile baseline and four fixed executable absence metadata checks'
$probe=@'
param([string]$Source,[string]$Owned,[string]$ProfileDigest)
$ErrorActionPreference='Stop'
Add-Type -Path $Source
$base=[IO.Path]::GetFullPath($Owned).TrimEnd([char]92)
$expected=@{roaming=(Join-Path $base 'AppData/Roaming');local=(Join-Path $base 'AppData/Local')}
$ids=[ordered]@{profile='5E6C858F-0E22-4760-9AFE-EA3317B67173';roaming='3EB685DB-65F9-4CF6-A03A-E3EF65729F3D';local='F1B32785-6FBA-4FCF-9D55-7B8E7F157091'}
$rows=@()
foreach($name in $ids.Keys){
  $value=$null
  $result=[FixtureKnownFolder]::Read($ids[$name],[ref]$value)
  $inside=$false;$match=$false
  if($result -eq 0 -and $value -and [IO.Path]::IsPathFullyQualified($value)){
    $value=[IO.Path]::GetFullPath($value).TrimEnd([char]92)
    $inside=[string]::Equals($value,$base,[StringComparison]::OrdinalIgnoreCase) -or $value.StartsWith($base+[char]92,[StringComparison]::OrdinalIgnoreCase)
    if($name -ceq 'profile'){
      $digest=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($value.ToUpperInvariant())))
      $match=$digest -ceq $ProfileDigest
    }else{$match=[string]::Equals($value,[IO.Path]::GetFullPath($expected[$name]),[StringComparison]::OrdinalIgnoreCase)}
  }
  $rows+=,[pscustomobject]@{folder=$name;hresult=$result;inside=$inside;matches_expected=$match}
}
ConvertTo-Json -InputObject $rows -Compress
'@
[IO.File]::WriteAllText($nativeProbe,$probe,[Text.UTF8Encoding]::new($false))
$tokens=$null;$errors=$null
$null=[System.Management.Automation.Language.Parser]::ParseFile($nativeProbe,[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'Native known-folder probe parser rejected'}
$psi=[Diagnostics.ProcessStartInfo]::new()
$psi.FileName=(Get-Command pwsh).Source
$psi.UseShellExecute=$false
$psi.RedirectStandardOutput=$true
$psi.RedirectStandardError=$true
foreach($arg in @('-NoProfile','-NonInteractive','-File',$nativeProbe,'-Source',$nativeSource,'-Owned',$fixtureHome,'-ProfileDigest',$profileDigest)){$psi.ArgumentList.Add($arg)}
foreach($key in $appEnv.Keys){$psi.Environment[$key]=$appEnv[$key]}
$child=[Diagnostics.Process]::new();$child.StartInfo=$psi
try{
  if(!$child.Start()){throw 'Native known-folder child start failed'}
  $stdout=$child.StandardOutput.ReadToEndAsync();$stderr=$child.StandardError.ReadToEndAsync()
  if(!$child.WaitForExit(30000)){try{$child.Kill($true)}catch{};throw 'Native known-folder child timeout'}
  if($child.ExitCode -ne 0 -or !$stdout.Wait(2000) -or !$stderr.Wait(2000) -or $stderr.Result.Length -or $stdout.Result.Length -gt 4096){throw 'Native known-folder child rejected or invalid output'}
  $rows=@(ConvertFrom-Json -InputObject $stdout.Result)
  if($rows.Count -ne 3){throw 'Native known-folder receipt count mismatch'}
  foreach($name in @('profile','roaming','local')){
    $found=@($rows|Where-Object {$_.folder -ceq $name})
    if($found.Count -ne 1){throw 'Native known-folder receipt ambiguous'}
    $r=$found[0]
    if(($r.hresult -isnot [long] -and $r.hresult -isnot [int]) -or $r.inside -isnot [bool] -or $r.matches_expected -isnot [bool]){throw 'Native known-folder receipt invalid'}
    Write-Host ('ACTUAL_NATIVE_FOLDER '+$name+' HRESULT='+$r.hresult+' inside_owned='+$r.inside+' matches_expected='+$r.matches_expected)
    if($r.hresult -ne 0 -or !$r.matches_expected -or ($name -ceq 'profile' -and $r.inside) -or ($name -cne 'profile' -and !$r.inside)){throw 'Native known-folder isolation mismatch'}
  }
}catch{throw 'Native known-folder preflight failed closed; no app launched'}finally{$child.Dispose();$profileDigest=$null}
Write-Host 'PASS native Profile baseline unchanged; synthetic canonical Roaming and Local exact; no settings inspected'
$modelDriver='desktop/windows-service-probe/retained-model-uia-driver.ps1'
if((git rev-parse 'HEAD:desktop/windows-service-probe/uia-driver.ps1') -cne 'e61277a266ee77ac74ae6e3e99a0cc24dfde1b65' -or (git rev-parse "HEAD:$modelDriver") -cne '44276fc0a9438b94c8063d1378ead52ea4bbdacf'){throw 'Exact known native UI drivers changed'}
$modelTool=Join-Path $rootPath 'owned-model-uia-driver.ps1'
python -c "import pathlib,subprocess,sys; pathlib.Path(sys.argv[2]).write_bytes(subprocess.check_output(['git','show','HEAD:'+sys.argv[1]]))" $modelDriver $modelTool
if($LASTEXITCODE -ne 0 -or (Get-FileHash -LiteralPath $modelTool -Algorithm SHA256).Hash.ToLowerInvariant() -cne 'a7de956da843534df8ba5f97dc21a8ef20829d1f4eaf83e917a722ab6575297a'){throw 'Exact synthetic model driver bytes mismatch'}
$tokens=$null;$errors=$null
$null=[System.Management.Automation.Language.Parser]::ParseFile($modelTool,[ref]$tokens,[ref]$errors)
if($errors.Count){throw 'Exact synthetic model driver parser rejected'}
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
    if($p.Path -and $p.Path -ieq $expected){Stop-Process -Id $p.Id -Force; if(!$p.WaitForExit(10000)){throw 'Exact owned shell did not exit'}}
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
    elseif($static -match 'Physical fallback'){$category='physical_hit_unverified'}
    Write-Host ('OWNED_UI_CLICK_REJECTED '+$Name+' role='+$target.Type+' bounds='+($target.Bounds -join ',')+' category='+$category)
    Start-Sleep -Milliseconds 400
  }
  throw ('Actual UI click failed: '+$Name)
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
function PhysicalModelClick([int]$TargetPid,[string]$Name,[string]$Id=''){
  if(!((($Name -ceq 'OpenAI compatible' -or $Name -ceq 'Task settings') -and !$Id) -or ($Name -ceq 'Save & select' -and $Id -ceq 'save-provider'))){throw 'Unexpected exact model fixture target'}
  $ui=Snapshot $TargetPid
  if(!$ui){throw 'Owned model snapshot unavailable'}
  $found=@($ui.controls|Where-Object {$_.Enabled -and $_.Name -ceq $Name -and $_.Type -ceq 'Button' -and $_.Id -ceq $Id -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  if($found.Count -ne 1){throw 'Owned physical model control not unique and visible'}
  $bounds=$found[0].Bounds -join ','
  $args=@('-NoProfile','-File',$modelTool,'-TargetPid',$TargetPid,'-Operation','click','-Name',$Name,'-Type','Button','-ExactBounds',$bounds)
  if($Id){$args+=@('-AutomationId',$Id)}
  $reply=& powershell.exe @args 2>&1
  if($LASTEXITCODE -ne 0){
    $static=$reply|Out-String
    $category='guarded_physical_action_refused'
    if($static -match 'Exact Save physical clickable point unavailable'){$category='save_point_unavailable'}
    elseif($static -match 'Exact Save physical clickable point outside observed bounds'){$category='save_point_outside_bounds'}
    Write-Host ('MODEL_PHYSICAL_CLICK_REJECTED '+$Name+' category='+$category)
    throw 'Exact model physical click rejected'
  }
  $r=$reply|ConvertFrom-Json
  if(!$r.ok -or $r.method -cne 'HitTestedNavClick' -or $r.name -cne $Name -or $r.id -cne $Id -or $r.type -cne 'Button' -or ($r.bounds -join ',') -cne $bounds -or $r.duplicateCount -ne 1){throw 'Exact model physical receipt mismatch'}
  Write-Host ('PASS actual owned physical model click '+$Name+' bounds='+$bounds)
}
function AssertModelField([int]$TargetPid,[string]$Name,[string]$Id,[string]$Expected){
  $raw=& powershell.exe -NoProfile -File $modelTool -TargetPid $TargetPid -Operation focus-evidence -Name $Name -Type Edit -AutomationId $Id -Value $Expected 2>&1
  if($LASTEXITCODE){throw 'Independent native synthetic field readback unavailable'}
  $r=$raw|ConvertFrom-Json
  if(!$r.found -or !$r.valueSupported -or !$r.valueMatches -or $r.valueLength -ne $Expected.Length){throw 'Independent native synthetic field readback mismatch'}
  Write-Host ('PASS actual independent synthetic field readback '+$Id)
}
function ObserveModelNotice([int]$TargetPid){
  $allowed=@('missing_model','missing_endpoint','invalid_model','invalid_url','invalid_url_credentials','url_host','url_secret','url_https','wrong_provider','missing_base_url','config_folder','config_create','encode_settings','save_failed')
  $present=$false;$visible=$false;$inside=$false;$offscreen=$false;$toast=$false
  $deadline=(Get-Date).AddSeconds(15)
  do{
    $raw=& powershell.exe -NoProfile -File $modelTool -TargetPid $TargetPid -Operation model-save-evidence 2>&1
    if($LASTEXITCODE){throw 'Actual owned Model Save evidence unavailable'}
    $r=$raw|ConvertFrom-Json
    $categories=@($r.knownErrors)
    foreach($category in $categories){if($category -cnotin $allowed){throw 'Unexpected native model error category'}}
    if($categories.Count){Write-Host ('ACTUAL_MODEL_SAVE_ERROR category='+($categories -join ','));throw 'Actual Model Save returned known error'}
    $present=$present -or ($r.noticeCount -gt 0)
    $visible=$visible -or ($r.visibleCount -gt 0)
    $inside=$inside -or ($r.centerInsideRootWorkCount -gt 0)
    $offscreen=$offscreen -or ($r.offscreenCount -gt 0)
    $toast=$toast -or [bool]$r.toast
    if($present -and $visible -and $inside){break}
    Start-Sleep -Milliseconds 250
  }while((Get-Date) -lt $deadline)
  Write-Host ('ACTUAL_MODEL_SAVE_NOTICE present='+$present+' UIA_visible='+$visible+' center_inside_root_work='+$inside+' offscreen='+$offscreen+' toast='+$toast)
  return ($present -and $visible -and $inside)
}
function AssertDirectModel([int]$TargetPid){
  Click $TargetPid 'Assistant' 'nav-assistant'
  $ui=WaitText $TargetPid 'Select model: fixture-integrity-only'
  $button=@($ui.controls|Where-Object {$_.Id -ceq 'model-picker-toggle' -and $_.Name -ceq 'Select model: fixture-integrity-only' -and $_.Type -ceq 'Button' -and $_.Enabled -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  if($button.Count -ne 1){throw 'Exact configured direct composer model label not independently observed'}
  Write-Host 'PASS actual visible direct composer model button exact synthetic label'
  AssertIdleCost $TargetPid
  $null=WaitText $TargetPid 'Task settings'
  PhysicalModelClick $TargetPid 'Task settings'
  $null=WaitText $TargetPid 'fixture-integrity-only'
  $raw=& powershell.exe -NoProfile -File $modelTool -TargetPid $TargetPid -Operation model-tile-evidence 2>&1
  if($LASTEXITCODE){throw 'Owned direct Task settings model tile evidence unavailable'}
  $r=$raw|ConvertFrom-Json
  if($r.visibleExactModelTileCount -ne 1){throw 'Exact configured direct Task settings model tile not independently observed'}
  Write-Host 'PASS actual Task settings exact synthetic model tile'
}
function AssertModelDiagnostics([int]$TargetPid,[string]$ExpectedReason){
  Click $TargetPid 'Diagnostics' 'nav-diagnostics'
  $null=WaitText $TargetPid 'System check'
  $sentinel='FREEFALL_NATIVE_MODEL_RECEIPT_'+[guid]::NewGuid().ToString('N')
  Set-Clipboard -Value $sentinel -ErrorAction Stop
  if((Get-Clipboard -Raw -ErrorAction Stop) -cne $sentinel){throw 'Synthetic model clipboard sentinel unavailable'}
  Click $TargetPid 'Copy report' 'copy-diagnostics'
  $deadline=(Get-Date).AddSeconds(15)
  do{
    try{$raw=Get-Clipboard -Raw -ErrorAction Stop}catch{Start-Sleep -Milliseconds 250;continue}
    if($null -eq $raw -or $raw -isnot [string] -or $raw -ceq $sentinel){Start-Sleep -Milliseconds 250;continue}
    if($raw.Length -gt 16384){throw 'Sanitized model report exceeds bound'}
    $lines=@($raw -split '\r?\n')
    if($lines.Count -lt 5 -or $lines[0] -cne 'Freefall Desktop 0.5.8'){Start-Sleep -Milliseconds 250;continue}
    $providers=@($lines|Where-Object {$_.StartsWith('Model provider: ',[StringComparison]::Ordinal)})
    $configured=@($lines|Where-Object {$_.StartsWith('Model configured: ',[StringComparison]::Ordinal)})
    $active=@($lines|Where-Object {$_.StartsWith('Task active: ',[StringComparison]::Ordinal)})
    $reasons=@($lines|Where-Object {$_.StartsWith('Desktop background: ',[StringComparison]::Ordinal)})
    if($providers.Count -gt 1 -or $configured.Count -gt 1 -or $active.Count -gt 1 -or $reasons.Count -gt 1){throw 'Fresh sanitized model diagnostics ambiguous'}
    if($providers.Count -ne 1 -or $configured.Count -ne 1 -or $active.Count -ne 1 -or $reasons.Count -ne 1){Start-Sleep -Milliseconds 250;continue}
    if($providers[0] -cne 'Model provider: openai-compatible' -or $configured[0] -cne 'Model configured: yes' -or $active[0] -cne 'Task active: no' -or $reasons[0] -cne ('Desktop background: '+$ExpectedReason)){throw 'Fresh sanitized model diagnostics mismatch'}
    Write-Host ('PASS actual sanitized report model_configured=yes direct_provider=true task_active=no readiness='+$ExpectedReason)
    return
  }while((Get-Date) -lt $deadline)
  throw 'Fresh sanitized model diagnostics receipt unavailable'
}
function AssertIdleCost([int]$TargetPid){
  $null=WaitText $TargetPid 'Task cost (USD)'
  $ui=WaitText $TargetPid 'Session cost (USD)'
  $task=@($ui.controls|Where-Object {$_.Name -ceq 'Task cost (USD)' -and $_.Type -ceq 'Group' -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  $session=@($ui.controls|Where-Object {$_.Name -ceq 'Session cost (USD)' -and $_.Type -ceq 'Group' -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  $unknownAll=@($ui.controls|Where-Object {$_.Name -ceq 'Cost unavailable' -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  $unknown=@($unknownAll|Where-Object {$_.Type -cin @('Text','StatusBar','Group')})
  $captionTask=@($ui.controls|Where-Object {$_.Name -ceq 'Task cost (USD)' -and $_.Type -ceq 'Text' -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  $captionSession=@($ui.controls|Where-Object {$_.Name -ceq 'Session cost (USD)' -and $_.Type -ceq 'Text' -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  function ValueAligned($labels){
    @($unknown|Where-Object {
      $v=$_.Bounds
      @($labels|Where-Object {[Math]::Abs($_.Bounds[0]-$v[0]) -le 8 -and $v[1] -ge ($_.Bounds[1]+$_.Bounds[3]-2) -and $v[1] -le ($_.Bounds[1]+$_.Bounds[3]+45)}).Count -gt 0
    })
  }
  function CostRects($rows){@($rows|ForEach-Object {$_.Bounds -join ','}|Sort-Object -Unique)}
  $legacyTask=@(CostRects @(ValueAligned $captionTask));$legacySession=@(CostRects @(ValueAligned $captionSession))
  Write-Host ('ACTUAL_IDLE_COST_LEGACY_CAPTION_DIAGNOSTIC task_caption_rects='+@(CostRects $captionTask).Count+' session_caption_rects='+@(CostRects $captionSession).Count+' task_value_rects='+$legacyTask.Count+' session_value_rects='+$legacySession.Count)
  $tg=@(CostRects $task);$sg=@(CostRects $session)
  if($tg.Count -ne 1 -or $sg.Count -ne 1 -or $tg[0] -ceq $sg[0]){
    Write-Host ('ACTUAL_IDLE_COST_GROUPS task_rects='+$tg.Count+' session_rects='+$sg.Count)
    throw 'Actual idle owned accessible cost groups unavailable or ambiguous'
  }
  $t=$task[0].Bounds;$g=$session[0].Bounds
  if($t[0] -lt ($g[0]+$g[2]) -and $g[0] -lt ($t[0]+$t[2]) -and $t[1] -lt ($g[1]+$g[3]) -and $g[1] -lt ($t[1]+$t[3])){throw 'Actual idle owned accessible cost groups overlap'}
  function WithinCostGroup($v,$group){
    return ($v[0] -ge $group[0] -and $v[1] -ge $group[1] -and ($v[0]+$v[2]) -le ($group[0]+$group[2]) -and ($v[1]+$v[3]) -le ($group[1]+$group[3]) -and ($v -join ',') -cne ($group -join ','))
  }
  $a=@(CostRects @($unknown|Where-Object {(WithinCostGroup $_.Bounds $t) -and !(WithinCostGroup $_.Bounds $g)}))
  $b=@(CostRects @($unknown|Where-Object {(WithinCostGroup $_.Bounds $g) -and !(WithinCostGroup $_.Bounds $t)}))
  $taskIds=@(CostRects @($unknownAll|Where-Object {$_.Id -ceq 'expense-task'}))
  $sessionIds=@(CostRects @($unknownAll|Where-Object {$_.Id -ceq 'expense-session'}))
  Write-Host ('ACTUAL_IDLE_COST_GROUPS task_rects='+$tg.Count+' session_rects='+$sg.Count+' task_value_rects='+$a.Count+' session_value_rects='+$b.Count+' task_id_rects='+$taskIds.Count+' session_id_rects='+$sessionIds.Count)
  $exposedIds=@($ui.controls|Where-Object {$_.Id -cin @('expense-task','expense-session') -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  if(@($exposedIds|Where-Object {$_.Name -cne 'Cost unavailable' -or $_.Type -cnotin @('Text','StatusBar','Group')}).Count -or $a.Count -ne 1 -or $b.Count -ne 1 -or $a[0] -ceq $b[0] -or ($taskIds.Count -gt 0 -and ($taskIds.Count -ne 1 -or $taskIds[0] -cne $a[0])) -or ($sessionIds.Count -gt 0 -and ($sessionIds.Count -ne 1 -or $sessionIds[0] -cne $b[0]))){throw 'Actual idle owned task and session cost unavailable receipts ambiguous'}
  Write-Host 'PASS actual native idle task and session accessible cost groups contain distinct unavailable values; no model request or billing'
}
function SetFreshOwnedWebView {
  $path=Join-Path $fixtureHome ('webview-'+[guid]::NewGuid().ToString('N'))
  if(Test-Path -LiteralPath $path){throw 'Fresh synthetic WebView path unexpectedly exists'}
  try{
    New-Item -ItemType Directory -Path $path|Out-Null
    $item=Get-Item -LiteralPath $path
    if(!$item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)){throw 'Invalid fresh synthetic WebView directory'}
  }catch{throw 'Fresh synthetic WebView creation failed'}
  $appEnv.WEBVIEW2_USER_DATA_FOLDER=$path
  Write-Host 'PASS fresh unique synthetic WebView directory created; prior profile not deleted'
}
function LaunchFreshOwned([int]$PreviousPid=0) {
  $exe=Join-Path $actual 'freefall-desktop.exe'
  $expected=[IO.Path]::GetFullPath($exe)
  $script:UiStage='owned_shell_exit'
  if($PreviousPid -gt 0){
    try{
      $prior=Get-Process -Id $PreviousPid -ErrorAction Stop
      if(!$prior.Path -or $prior.Path -ine $expected){throw 'Unexpected prior shell identity'}
      Stop-Process -Id $PreviousPid -Force -ErrorAction Stop
      if(!$prior.WaitForExit(10000)){throw 'Prior shell did not exit'}
    }catch{throw 'Exact owned prior shell exit failed'}
  }else{Stop-OwnedApp}
  $remaining=@(Get-Process -Name 'freefall-desktop' -ErrorAction SilentlyContinue|Where-Object {$_.Path -and $_.Path -ieq $expected})
  if($remaining.Count){throw 'Exact owned shell still present before relaunch'}
  Write-Host ('PASS exact owned shell exit before fresh launch previous_proven='+($PreviousPid -gt 0))
  $script:UiStage='fresh_webview_create'
  SetFreshOwnedWebView
  $script:UiStage='relaunch_start'
  $saved=@{}
  try{
    foreach($key in $appEnv.Keys){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$appEnv[$key],'Process')}
    $p=Start-Process -FilePath $exe -WorkingDirectory $actual -PassThru -ErrorAction Stop
  }catch{throw 'Exact owned fresh application launch failed'}
  finally{foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}}
  if(!$p -or $p.Id -lt 1 -or ($PreviousPid -gt 0 -and $p.Id -eq $PreviousPid)){throw 'Owned fresh application process identity invalid'}
  $script:UiStage='relaunch_wait'
  Write-Host 'PASS exact new owned application process started'
  return $p.Id
}
function ActualUI([string]$label,[string]$expectedReason='',[bool]$model=$false) {
  $targetPid=LaunchFreshOwned
  $priorClipboard=$null
  $restoreClipboard=$false
  try{
    $null=WaitText $targetPid 'Diagnostics' 75
    $script:UiStage='native_diagnostics'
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
      $script:UiStage='model_provider_input'
      Click $targetPid 'Models & providers' 'nav-models'
      $null=WaitText $targetPid 'Find a provider'
      TypeField $targetPid 'Find a provider' 'provider-search' 'OpenAI compatible'
      $null=WaitText $targetPid 'OpenAI compatible'
      PhysicalModelClick $targetPid 'OpenAI compatible'
      $null=WaitText $targetPid 'Model ID'
      TypeField $targetPid 'Model ID' 'provider-model' 'fixture-integrity-only'
      TypeField $targetPid 'API endpoint' 'provider-url' 'http://127.0.0.1:1/v1'
      AssertModelField $targetPid 'Model ID' 'provider-model' 'fixture-integrity-only'
      AssertModelField $targetPid 'API endpoint' 'provider-url' 'http://127.0.0.1:1/v1'
      $script:UiStage='model_physical_save'
      PhysicalModelClick $targetPid 'Save & select' 'save-provider'
      $script:UiStage='model_save_notice'
      $notice=ObserveModelNotice $targetPid
      $script:UiStage='model_first_composer_tile_cost'
      AssertDirectModel $targetPid
      $script:UiStage='model_first_report'
      AssertModelDiagnostics $targetPid $reason
      $targetPid=LaunchFreshOwned $targetPid
      $null=WaitText $targetPid 'Diagnostics' 75
      $script:UiStage='model_relaunch_fields'
      Click $targetPid 'Models & providers' 'nav-models'
      $null=WaitText $targetPid 'Model ID'
      AssertModelField $targetPid 'Model ID' 'provider-model' 'fixture-integrity-only'
      AssertModelField $targetPid 'API endpoint' 'provider-url' 'http://127.0.0.1:1/v1'
      Write-Host 'PASS actual reopened installed app persisted synthetic direct model and loopback endpoint with fresh WebView'
      $script:UiStage='model_relaunch_composer_tile_cost'
      AssertDirectModel $targetPid
      $script:UiStage='model_relaunch_report'
      AssertModelDiagnostics $targetPid $reason
      $script:UiStage='model_readiness'
      Click $targetPid 'Assistant' 'nav-assistant'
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
      $script:UiStage='original_notice_equivalence'
      if(!$notice){throw 'Actual persisted direct model verified but original visible success notice remains unverified'}
    }
  }finally{
    try{Stop-OwnedApp}finally{if($restoreClipboard){Set-Clipboard -Value ([string]$priorClipboard) -ErrorAction Stop}}
  }
}
$script:UiFailures=0
function RecordUI([string]$label,[string]$reason='',[bool]$model=$false){
  $script:UiStage='initial'
  try{ActualUI $label $reason $model}
  catch{
    $script:UiFailures++
    Write-Host ('ACTUAL_UI_GATE_FAILED '+$label+' category=owned_ui_verification stage='+$script:UiStage+' type='+$_.Exception.GetType().Name)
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
    Stop-OwnedApp
    SetFreshOwnedWebView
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
