$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$false
if($env:GITHUB_ACTIONS -cne 'true' -or $env:GITHUB_REPOSITORY -cne 'Persik1232155/freefall-UI' -or $env:GITHUB_REF -cne 'refs/heads/verify-windows-launcher-integrity-058' -or $env:FREEFALL_RETAINED_MODEL_MARKER -cne 'Verify retained Windows direct model selection from draft 498509212 only'){throw 'Exact retained model fixture scope mismatch'}
$env:FREEFALL_CI_LOOPBACK_GUARD='1'
$api='https://api.github.com/repos/Persik1232155/freefall-UI'
$headers=@{Authorization=('Bearer '+$env:GH_TOKEN);Accept='application/vnd.github+json';'X-GitHub-Api-Version'='2022-11-28'}
$releaseID=498509212
$tag='desktop-v0.5.8-windows-launcher-integrity-dev-51960508503-attempt-1'
$source='bd20426e69e66c08cb108fe9786365f136044c86'
$assets=@(
 @{id=946929754;name='Freefall-Desktop-0.5.8-integrity-repair-DEV-windows-x86_64-setup.exe';size=168328881;sha='cc23f31b616a8ae2707e2b27ad78dcfd4e239683d7e2e85294c110a0158a5044'},
 @{id=946931205;name='SHA256SUMS-windows-0.5.8.txt';size=136;sha='86a3a28456dbfc5b7c846147089895e2a9421548dc6b35f149cd712b6960452e'},
 @{id=946931279;name='CORE-BUILD-windows.txt';size=1061;sha='b6361d3857312073f0b0d03124b9c182bd4bcac7a150b08f7b60b96b55800563'},
 @{id=946931369;name='opencode-companion.manifest';size=983317;sha='9c3696009e2ad1eb991a0cd449d09ae6cb55d7941c957cf3c5b75a06b9f546d2'}
)
function AssertDraft {
  $release=Invoke-RestMethod -Uri "$api/releases/$releaseID" -Headers $headers
  if($release.id -ne $releaseID -or !$release.draft -or $release.prerelease -or $release.published_at -or $release.name -cne '[PRIVATE UNVERIFIED - INSTALLED GUI PENDING] Freefall Desktop 0.5.8 Windows' -or $release.body -cne 'Private Windows verification candidate retained after exact package extraction, bundle token, checksum and extracted native runtime integrity. Installed clean/upgrade/tamper, Diagnostics/model/recipient and shortcut gates are pending or unverified. Build source bd20426e69e66c08cb108fe9786365f136044c86; run 51960508503 attempt 1. NOT FOR DISTRIBUTION. Do not publish or promote unless all actual gates succeed and root reviews the exact draft.' -or $release.tag_name -cne $tag -or $release.target_commitish -cne $source -or @($release.assets).Count -ne 4){throw 'Exact unchanged private UNVERIFIED draft identity mismatch'}
  foreach($asset in $assets){
    $rows=@($release.assets|Where-Object {$_.id -eq $asset.id -and $_.name -ceq $asset.name -and $_.state -ceq 'uploaded' -and [long]$_.size -eq [long]$asset.size -and $_.digest -ceq ('sha256:'+$asset.sha)})
    if($rows.Count -ne 1){throw 'Exact unchanged private draft asset union mismatch'}
    $a=Invoke-RestMethod -Uri "$api/releases/assets/$($asset.id)" -Headers $headers
    if($a.id -ne $asset.id -or $a.name -cne $asset.name -or $a.state -cne 'uploaded' -or [long]$a.size -ne [long]$asset.size -or $a.digest -cne ('sha256:'+$asset.sha)){throw 'Exact unchanged private numeric asset identity mismatch'}
  }
  $ref=Invoke-WebRequest -Method Get -Uri "$api/git/ref/tags/$tag" -Headers $headers -SkipHttpErrorCheck
  if([int]$ref.StatusCode -ne 404){throw 'Unexpected published tag for private candidate'}
  Write-Host ('PASS exact unchanged unpublished private draft and four asset identities '+$releaseID)
}
AssertDraft
$rootPath=Join-Path $env:RUNNER_TEMP ('ff-model-'+[guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -ItemType Directory -Path $rootPath|Out-Null
$candidate=Join-Path $rootPath 'candidate'
New-Item -ItemType Directory -Path $candidate|Out-Null
foreach($asset in $assets){
  $file=Join-Path $candidate $asset.name
  curl.exe --fail --silent --show-error --location --proto '=https' --tlsv1.2 -H "Authorization: Bearer $env:GH_TOKEN" -H 'Accept: application/octet-stream' -H 'X-GitHub-Api-Version: 2022-11-28' -o $file "$api/releases/assets/$($asset.id)"
  if($LASTEXITCODE -ne 0 -or (Get-Item -LiteralPath $file).Length -ne $asset.size -or (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant() -cne $asset.sha){throw 'Exact retained asset download mismatch'}
  Write-Host ('PASS retained exact private asset '+$asset.id+' '+$asset.sha)
}
Remove-Item Env:GH_TOKEN -ErrorAction Stop
Remove-Item Env:GITHUB_TOKEN -ErrorAction SilentlyContinue
$NewInstaller=Join-Path $candidate $assets[0].name
$extract=Join-Path $env:LOCALAPPDATA ("Temp/FreefallRetainedModel-"+[guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $extract|Out-Null
$sid=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
icacls.exe $extract /inheritance:r /grant:r "*${sid}:(OI)(CI)F" "*S-1-5-18:(OI)(CI)F" "*S-1-5-32-544:(OI)(CI)F"
if($LASTEXITCODE){throw 'Exact retained extraction ACL failed'}
$nsis=Join-Path $extract 'nsis'
New-Item -ItemType Directory -Path $nsis|Out-Null
$seven=(Get-Command 7z.exe -ErrorAction SilentlyContinue).Source
if(!$seven){$seven=Join-Path $env:ProgramFiles '7-Zip/7z.exe'}
& $seven x -y "-o$nsis" $NewInstaller|Out-Null
if($LASTEXITCODE){throw 'Exact retained extraction failed'}
python desktop/scripts/verify-windows-candidate.py $extract $candidate (Join-Path $candidate 'opencode-companion.manifest') nsis
if($LASTEXITCODE){throw 'Exact retained package verification failed'}
$apps=@(Get-ChildItem -LiteralPath $nsis -Recurse -File -Filter 'freefall-desktop.exe')
if($apps.Count -ne 1){throw 'Exact extracted shell missing'}
$NewExpected=$apps[0].Directory.FullName
$pre=Start-Process -FilePath $apps[0].FullName -ArgumentList '--verify-installed-runtime' -WorkingDirectory $NewExpected -PassThru
if(!$pre.WaitForExit(60000)){Stop-Process -Id $pre.Id -Force;throw 'Exact extracted native verification timeout'}
if($pre.ExitCode -ne 0){throw 'Exact retained native extracted verification failed'}
Write-Host 'PASS exact retained package/extraction/native verifier'
$actual=Join-Path $rootPath 'Freefall Install Fixture'
$fields=@{}
foreach($line in Get-Content -LiteralPath (Join-Path $candidate 'CORE-BUILD-windows.txt')){$colon=$line.IndexOf(': ');if($colon -gt 0){$fields[$line.Substring(0,$colon)]=$line.Substring($colon+2)}}
$budget=[int]$fields['Windows installer maximum path units']
if($budget -lt 40 -or $actual.Length -gt $budget){throw 'Exact retained fixture installation path exceeds verified budget'}
$audit=(Resolve-Path 'desktop/scripts/verify-versioned-windows-layout.py').Path
$fixtureHome=Join-Path $rootPath 'fixture-home'
New-Item -ItemType Directory -Path $fixtureHome|Out-Null
$appEnv=@{HOME=$fixtureHome;USERPROFILE=$fixtureHome;XDG_CONFIG_HOME=(Join-Path $fixtureHome 'config');XDG_DATA_HOME=(Join-Path $fixtureHome 'data');XDG_CACHE_HOME=(Join-Path $fixtureHome 'cache');XDG_STATE_HOME=(Join-Path $fixtureHome 'state');APPDATA=(Join-Path $fixtureHome 'appdata');LOCALAPPDATA=(Join-Path $fixtureHome 'localappdata');WEBVIEW2_USER_DATA_FOLDER=(Join-Path $fixtureHome 'webview')}
foreach($dir in $appEnv.Values){New-Item -ItemType Directory -Force $dir|Out-Null}
$baseDriver='desktop/windows-service-probe/uia-driver.ps1'
$installedFixture='desktop/scripts/verify-versioned-windows-installed.ps1'
if((git rev-parse "HEAD:$baseDriver") -cne 'e61277a266ee77ac74ae6e3e99a0cc24dfde1b65' -or (git rev-parse "HEAD:$installedFixture") -cne 'dfb186999879453c1464b4d834f6016845b54473'){throw 'Exact previously proven native fixture blobs changed'}
function ReplaceExact([string]$text,[string]$old,[string]$new){
  $i=$text.IndexOf($old,[StringComparison]::Ordinal)
  if($i -lt 0 -or $text.IndexOf($old,$i+$old.Length,[StringComparison]::Ordinal) -ge 0){throw 'Exact synthetic fixture transform failed'}
  return $text.Substring(0,$i)+$new+$text.Substring($i+$old.Length)
}
$driver=[IO.File]::ReadAllText((Resolve-Path $baseDriver).Path).Replace("`r`n","`n")
$driver=ReplaceExact $driver "'snapshot','click','type'" "'snapshot','click','model-save-evidence','model-tile-evidence','type'"
$oldMap=@'
@{'Diagnostics'='nav-diagnostics';'Models & providers'='nav-models';'Assistant'='nav-assistant';'Verify'='check-integrity';'Copy report'='copy-diagnostics'}
'@
$newMap=@'
@{'Diagnostics'='nav-diagnostics';'Models & providers'='nav-models';'Assistant'='nav-assistant';'Verify'='check-integrity';'Copy report'='copy-diagnostics';'OpenAI compatible'='';'Save & select'='save-provider';'Task settings'=''}
'@
$driver=ReplaceExact $driver $oldMap $newMap
$oldGate=@'
  $bounds=$controlCandidates[0].Bounds
  if($bounds[2] -lt 2 -or $bounds[3] -lt 2){throw 'Exact navigation rectangle is not visible'}
'@
$newGate=@'
  if(($Name -cin @('OpenAI compatible','Save & select','Task settings')) -and $controlCandidates.Count -ne 1){throw 'Exact synthetic model control not unique'}
  $bounds=$controlCandidates[0].Bounds
  if($bounds[2] -lt 2 -or $bounds[3] -lt 2){throw 'Exact navigation rectangle is not visible'}
'@
$driver=ReplaceExact $driver $oldGate $newGate
$oldPoint=@'
  $y=[int][Math]::Floor($bounds[1]+$bounds[3]/2)
  $hit=[System.Windows.Automation.AutomationElement]::FromPoint
'@
$newPoint=@'
  $y=[int][Math]::Floor($bounds[1]+$bounds[3]/2)
  if($AutomationId -ceq 'save-provider'){
    $physicalPoint=[System.Windows.Point]::new(0,0)
    if(!$controlCandidates[0].Element.TryGetClickablePoint([ref]$physicalPoint)){throw 'Exact Save physical clickable point unavailable'}
    $x=[int][Math]::Floor($physicalPoint.X);$y=[int][Math]::Floor($physicalPoint.Y)
    if($x -lt $bounds[0] -or $x -ge ($bounds[0]+$bounds[2]) -or $y -lt $bounds[1] -or $y -ge ($bounds[1]+$bounds[3])){throw 'Exact Save physical clickable point outside observed bounds'}
  }
  $hit=[System.Windows.Automation.AutomationElement]::FromPoint
'@
$driver=ReplaceExact $driver $oldPoint $newPoint
$evidence=@'
if($Operation -ceq 'model-save-evidence'){
  if($Name -or $Type -or $AutomationId -or $Value -or $ExactBounds){throw 'Synthetic model save evidence does not accept a target'}
  $notice='Selected. The engine will use this configuration on the next task.'
  $known=[ordered]@{
    missing_model='Enter the model ID before saving.'
    missing_endpoint='Enter a model API endpoint.'
    invalid_model='Enter a valid model ID; choose a model that supports images.'
    invalid_url='Enter a valid base URL.'
    invalid_url_credentials='Enter a valid base URL without spaces or credentials.'
    url_host='The base URL must have a host.'
    url_secret='Base URLs cannot include credentials, queries or fragments.'
    url_https='Use HTTPS for remote providers; HTTP is allowed only on this computer.'
    wrong_provider='Unknown provider. Choose a provider from the catalog.'
    missing_base_url='Enter a base URL.'
    config_folder='Could not find the app configuration folder.'
    config_create='Could not create the app configuration folder.'
    encode_settings='Could not encode settings.'
    save_failed='Could not save provider settings. Existing settings were not replaced.'
  }
  $notices=0;$visibleNotices=0;$offscreenNotices=0;$insideNotices=0;$toast=$false;$errors=@()
  $rb=$root.Current.BoundingRectangle;$work=[Windows.Forms.Screen]::FromHandle($hwnd).WorkingArea
  $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  foreach($e in $all){
    try{
      $label=$e.Current.Name
      if(!$label){continue}
      if($label.Contains($notice)){
        $notices++;$b=$e.Current.BoundingRectangle
        if($e.Current.IsOffscreen -or $b.Width -le 0 -or $b.Height -le 0){$offscreenNotices++}
        else{
          $visibleNotices++
          $x=[int][Math]::Floor($b.X+$b.Width/2);$y=[int][Math]::Floor($b.Y+$b.Height/2)
          if($rb.Contains([System.Windows.Point]::new($x,$y)) -and $work.Contains($x,$y)){$insideNotices++}
        }
      }
      if($label.Contains('Model settings saved') -and !$e.Current.IsOffscreen){$toast=$true}
      foreach($category in $known.Keys){if($label.Contains($known[$category])){$errors+=$category}}
    }catch{}
  }
  [pscustomobject]@{noticeCount=$notices;visibleCount=$visibleNotices;offscreenCount=$offscreenNotices;centerInsideRootWorkCount=$insideNotices;toast=$toast;knownErrors=@($errors|Sort-Object -Unique)}|ConvertTo-Json -Depth 3 -Compress
  exit 0
}
if($Operation -ceq 'model-tile-evidence'){
  if($Name -or $Type -or $AutomationId -or $Value -or $ExactBounds){throw 'Synthetic model tile evidence does not accept a target'}
  $count=0
  $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  foreach($button in $all){
    try{
      if($button.Current.ControlType -ne [System.Windows.Automation.ControlType]::Button -or $button.Current.IsOffscreen -or !$button.Current.IsEnabled){continue}
      $b=$button.Current.BoundingRectangle
      if($b.Width -le 0 -or $b.Height -le 0){continue}
      $label=[string]$button.Current.Name
      $provider=$label.Contains('OpenAI compatible');$model=$label.Contains('fixture-integrity-only')
      $children=$button.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
      foreach($child in $children){
        if($child.Current.IsOffscreen){continue}
        $label=[string]$child.Current.Name
        if($label -ceq 'OpenAI compatible'){$provider=$true}
        if($label -ceq 'fixture-integrity-only'){$model=$true}
      }
      if($provider -and $model){$count++}
    }catch{}
  }
  [pscustomobject]@{visibleExactModelTileCount=$count}|ConvertTo-Json -Compress
  exit 0
}
'@
$before=@'
$elements=Elements
if ($Operation -eq 'snapshot')
'@
$driver=ReplaceExact $driver $before ($evidence+"`n"+$before)
$tool=Join-Path $rootPath 'owned-retained-model-driver.ps1'
[IO.File]::WriteAllText($tool,$driver,[Text.UTF8Encoding]::new($false))
if((Get-FileHash -LiteralPath $tool -Algorithm SHA256).Hash.ToLowerInvariant() -cne 'a7de956da843534df8ba5f97dc21a8ef20829d1f4eaf83e917a722ab6575297a'){throw 'Exact test-only physical model driver hash mismatch'}
foreach($path in @($tool,(Resolve-Path $installedFixture).Path)){
  $tokens=$null;$errors=$null
  $ast=[System.Management.Automation.Language.Parser]::ParseFile($path,[ref]$tokens,[ref]$errors)
  if($errors.Count){throw 'Exact native model fixture parser rejected source'}
}
$tokens=$null;$errors=$null
$ast=[System.Management.Automation.Language.Parser]::ParseFile((Resolve-Path $installedFixture).Path,[ref]$tokens,[ref]$errors)
foreach($name in @('Stop-OwnedApp','Install','Uninstall','Inspect','NativeVerify','Snapshot','WaitText','Click','TypeField')){
  $found=@($ast.FindAll({param($n) $n -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -ceq $name},$true))
  if($found.Count -ne 1){throw 'Exact native model helper missing or ambiguous'}
  . ([ScriptBlock]::Create($found[0].Extent.Text))
}
function LaunchOwned {
  Stop-OwnedApp
  $saved=@{}
  try{
    foreach($key in $appEnv.Keys){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$appEnv[$key],'Process')}
    $p=Start-Process -FilePath (Join-Path $actual 'freefall-desktop.exe') -WorkingDirectory $actual -PassThru
  }finally{foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}}
  $null=WaitText $p.Id 'Diagnostics' 75
  return $p.Id
}
function PhysicalModelClick([int]$TargetPid,[string]$Name,[string]$Id=''){
  if(!((($Name -ceq 'OpenAI compatible' -or $Name -ceq 'Task settings') -and !$Id) -or ($Name -ceq 'Save & select' -and $Id -ceq 'save-provider'))){throw 'Unexpected exact synthetic model click'}
  $ui=Snapshot $TargetPid
  if(!$ui){throw 'Synthetic model click snapshot unavailable'}
  $found=@($ui.controls|Where-Object {$_.Enabled -and $_.Name -ceq $Name -and $_.Type -ceq 'Button' -and $_.Id -ceq $Id -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
  if($found.Count -ne 1){throw 'Synthetic model click unique visible target unavailable'}
  $bounds=$found[0].Bounds -join ','
  $args=@('-NoProfile','-File',$tool,'-TargetPid',$TargetPid,'-Operation','click','-Name',$Name,'-Type','Button','-ExactBounds',$bounds)
  if($Id){$args+=@('-AutomationId',$Id)}
  $reply=& powershell.exe @args 2>&1
  if($LASTEXITCODE -ne 0){
    $static=$reply|Out-String
    $category='guarded_physical_action_refused'
    if($static -match 'Exact Save physical clickable point unavailable'){$category='save_point_unavailable'}
    elseif($static -match 'Exact Save physical clickable point outside observed bounds'){$category='save_point_outside_bounds'}
    elseif($static -match 'Exact owned navigation controls disagreed'){$category='fresh_bounds_changed'}
    Write-Host ('MODEL_PHYSICAL_CLICK_REJECTED '+$Name+' category='+$category)
    throw 'Exact synthetic model physical click rejected'
  }
  $r=$reply|ConvertFrom-Json
  if(!$r.ok -or $r.method -cne 'HitTestedNavClick' -or $r.name -cne $Name -or $r.type -cne 'Button' -or $r.id -cne $Id -or ($r.bounds -join ',') -cne $bounds -or $r.duplicateCount -ne 1){throw 'Exact synthetic model physical click receipt mismatch'}
  Write-Host ('PASS actual owned physical model click '+$Name+' bounds='+$bounds)
}
function AssertField([int]$TargetPid,[string]$Name,[string]$Id,[string]$Value){
  $raw=& powershell.exe -NoProfile -File $tool -TargetPid $TargetPid -Operation focus-evidence -Name $Name -Type Edit -AutomationId $Id -Value $Value 2>&1
  if($LASTEXITCODE){throw 'Exact independent model field readback failed'}
  $r=$raw|ConvertFrom-Json
  if(!$r.found -or !$r.valueSupported -or !$r.valueMatches -or $r.valueLength -ne $Value.Length){throw 'Exact independent model field did not match synthetic value'}
  Write-Host ('PASS exact independent synthetic field readback '+$Id)
}
function ModelEvidence([int]$TargetPid){
  $raw=& powershell.exe -NoProfile -File $tool -TargetPid $TargetPid -Operation model-save-evidence 2>&1
  if($LASTEXITCODE){throw 'Exact owned model save evidence unavailable'}
  $r=$raw|ConvertFrom-Json
  $allowed=@('missing_model','missing_endpoint','invalid_model','invalid_url','invalid_url_credentials','url_host','url_secret','url_https','wrong_provider','missing_base_url','config_folder','config_create','encode_settings','save_failed')
  foreach($e in @($r.knownErrors)){if($e -cnotin $allowed){throw 'Unexpected model error category'}}
  return $r
}
function AssertModelTile([int]$TargetPid){
  Click $TargetPid 'Assistant' 'nav-assistant'
  $null=WaitText $TargetPid 'Task settings'
  PhysicalModelClick $TargetPid 'Task settings'
  $null=WaitText $TargetPid 'fixture-integrity-only'
  $raw=& powershell.exe -NoProfile -File $tool -TargetPid $TargetPid -Operation model-tile-evidence 2>&1
  if($LASTEXITCODE){throw 'Exact configured direct model tile evidence unavailable'}
  $r=$raw|ConvertFrom-Json
  if($r.visibleExactModelTileCount -ne 1){throw 'Exact configured direct model tile not independently observed'}
  Write-Host 'PASS actual Assistant Task settings shows exact configured synthetic model tile'
}
function ReadModelReport([int]$TargetPid){
  Click $TargetPid 'Diagnostics' 'nav-diagnostics'
  $null=WaitText $TargetPid 'System check'
  $sentinel='FREEFALL_NATIVE_MODEL_RECEIPT_'+[guid]::NewGuid().ToString('N')
  Set-Clipboard -Value $sentinel -ErrorAction Stop
  if((Get-Clipboard -Raw -ErrorAction Stop) -cne $sentinel){throw 'Could not establish exact synthetic model clipboard sentinel'}
  Click $TargetPid 'Copy report' 'copy-diagnostics'
  $deadline=(Get-Date).AddSeconds(15)
  while((Get-Date) -lt $deadline){
    try{$raw=Get-Clipboard -Raw -ErrorAction Stop}catch{Start-Sleep -Milliseconds 250;continue}
    if($raw -cne $sentinel){
      if($null -eq $raw -or $raw -isnot [string]){Start-Sleep -Milliseconds 250;continue}
      if($raw.Length -gt 16384){throw 'Fresh sanitized model report invalid'}
      $lines=@($raw -split '\r?\n')
      if($lines.Count -lt 5 -or $lines[0] -cne 'Freefall Desktop 0.5.8'){Start-Sleep -Milliseconds 250;continue}
      $providers=@($lines|Where-Object {$_.StartsWith('Model provider: ',[StringComparison]::Ordinal)})
      $configured=@($lines|Where-Object {$_.StartsWith('Model configured: ',[StringComparison]::Ordinal)})
      $active=@($lines|Where-Object {$_.StartsWith('Task active: ',[StringComparison]::Ordinal)})
      $reasons=@($lines|Where-Object {$_.StartsWith('Desktop background: ',[StringComparison]::Ordinal)})
      if($providers.Count -gt 1 -or $configured.Count -gt 1 -or $active.Count -gt 1 -or $reasons.Count -gt 1){throw 'Fresh sanitized model receipt fields ambiguous'}
      if($providers.Count -ne 1 -or $configured.Count -ne 1 -or $active.Count -ne 1 -or $reasons.Count -ne 1){Start-Sleep -Milliseconds 250;continue}
      if($providers[0] -cne 'Model provider: openai-compatible' -or $configured[0] -cne 'Model configured: yes' -or $active[0] -cne 'Task active: no'){throw 'Actual sanitized receipt does not prove configured synthetic direct model'}
      $reason=$reasons[0].Substring(20)
      $valid=@('ready','elevated_token','desktop_station_unavailable','desktop_locked_or_secure','token_unverified','uiaccess_token','session_unavailable','integrity_unsupported','capture_initialization_failed','display_count_unsupported','capture_geometry_unavailable','windows_initialization_failed')
      if($reason -cnotin $valid){throw 'Actual desktop readiness is not a supported retained fixture reason'}
      Write-Host ('PASS actual sanitized report model_configured=yes direct_provider=true task_active=no readiness='+$reason)
      return $reason
    }
    Start-Sleep -Milliseconds 250
  }
  throw 'Fresh sanitized model report was not copied'
}
function AssertReadiness([int]$TargetPid,[string]$Reason){
  Click $TargetPid 'Assistant' 'nav-assistant'
  TypeField $TargetPid 'Your task' 'prompt' 'Synthetic readiness fixture. Do not perform any action.'
  $ui=WaitText $TargetPid 'Start'
  $starts=@($ui.controls|Where-Object {$_.Id -ceq 'start-task' -and $_.Name -ceq 'Start' -and $_.Type -ceq 'Button'})
  if($starts.Count -ne 1){throw 'Actual readiness Start control not independently identified'}
  if($Reason -cne 'ready'){
    if($starts[0].Enabled){throw 'Start enabled despite unavailable desktop readiness'}
    Write-Host 'PASS actual model selected and Start fail-closed; active consent/inference not run on unavailable ordinary desktop'
  }else{
    if(!$starts[0].Enabled){throw 'Ready model Start unexpectedly disabled'}
    Click $TargetPid 'Start' 'start-task'
    $null=WaitText $TargetPid 'Start task?'
    Click $TargetPid 'Start task' 'dialog-confirm'
    $null=WaitText $TargetPid 'Desktop control consent' 45
    Click $TargetPid 'Cancel'
    $null=WaitText $TargetPid 'Task failed' 45
    Write-Host 'PASS actual model selected and desktop consent denied before screen approval or inference'
  }
}
$priorClipboard=Get-Clipboard -Raw -ErrorAction Stop
$noticeEquivalent=$false
try{
  Install $NewInstaller 'retained-model-clean'
  Inspect 'retained-model-clean' $NewExpected
  NativeVerify 'retained-model-clean' $true
  $targetPid=LaunchOwned
  Click $targetPid 'Models & providers' 'nav-models'
  $null=WaitText $targetPid 'Find a provider'
  TypeField $targetPid 'Find a provider' 'provider-search' 'OpenAI compatible'
  $null=WaitText $targetPid 'OpenAI compatible'
  PhysicalModelClick $targetPid 'OpenAI compatible'
  $null=WaitText $targetPid 'Model ID'
  TypeField $targetPid 'Model ID' 'provider-model' 'fixture-integrity-only'
  TypeField $targetPid 'API endpoint' 'provider-url' 'http://127.0.0.1:1/v1'
  AssertField $targetPid 'Model ID' 'provider-model' 'fixture-integrity-only'
  AssertField $targetPid 'API endpoint' 'provider-url' 'http://127.0.0.1:1/v1'
  PhysicalModelClick $targetPid 'Save & select' 'save-provider'
  $deadline=(Get-Date).AddSeconds(15)
  $noticePresent=$false;$noticeVisible=$false;$noticeInside=$false;$noticeOffscreen=$false;$toast=$false
  while((Get-Date) -lt $deadline){
    $e=ModelEvidence $targetPid
    if(@($e.knownErrors).Count){Write-Host ('ACTUAL_MODEL_SAVE_ERROR category='+($e.knownErrors -join ','));throw 'Actual native direct model Save reported known error'}
    $noticePresent=$noticePresent -or ($e.noticeCount -gt 0)
    $noticeVisible=$noticeVisible -or ($e.visibleCount -gt 0)
    $noticeInside=$noticeInside -or ($e.centerInsideRootWorkCount -gt 0)
    $noticeOffscreen=$noticeOffscreen -or ($e.offscreenCount -gt 0)
    $toast=$toast -or [bool]$e.toast
    if($noticeVisible -and $noticeInside){break}
    Start-Sleep -Milliseconds 250
  }
  $noticeEquivalent=$noticePresent -and $noticeVisible -and $noticeInside
  Write-Host ('ACTUAL_MODEL_SAVE_NOTICE present='+$noticePresent+' UIA_visible='+$noticeVisible+' center_inside_root_work='+$noticeInside+' offscreen='+$noticeOffscreen+' toast='+$toast)
  AssertModelTile $targetPid
  $reason=ReadModelReport $targetPid
  AssertReadiness $targetPid $reason
  Stop-OwnedApp
  $targetPid=LaunchOwned
  Click $targetPid 'Models & providers' 'nav-models'
  $null=WaitText $targetPid 'Model ID'
  AssertField $targetPid 'Model ID' 'provider-model' 'fixture-integrity-only'
  AssertField $targetPid 'API endpoint' 'provider-url' 'http://127.0.0.1:1/v1'
  Write-Host 'PASS actual reopened installed app persisted exact synthetic direct model and loopback endpoint via independent GUI readback'
  AssertModelTile $targetPid
  $reason=ReadModelReport $targetPid
  AssertReadiness $targetPid $reason
  Stop-OwnedApp
  if($reason -cne 'ready'){
    $saved=@{}
    try{
      foreach($key in $appEnv.Keys){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$appEnv[$key],'Process')}
      & desktop/scripts/verify-windows-launcher.ps1 -App (Join-Path $actual 'freefall-desktop.exe') -FixtureRoot $rootPath
      if($LASTEXITCODE){throw 'Actual retained launcher fixture failed'}
    }finally{foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}}
  }else{Write-Host 'Retained external shortcut disabled-Start fixture skipped on genuinely ready desktop; previous exact installed package shortcut gate remains separate'}
  Inspect 'retained-model-after-ui' $NewExpected
  NativeVerify 'retained-model-after-ui' $true
  Write-Host ('PASS actual same-binary direct model physical Save, configured model tile, report, persisted restart fields and readiness; original_notice_equivalent='+$noticeEquivalent)
  if(!$noticeEquivalent){throw 'Actual persisted direct model verified but original visible success notice remains unverified'}
}finally{
  try{
    Stop-OwnedApp
    if(Test-Path -LiteralPath (Join-Path $actual 'uninstall.exe') -PathType Leaf){Uninstall}
  }finally{
    try{Set-Clipboard -Value ([string]$priorClipboard) -ErrorAction Stop}
    finally{
      foreach($asset in $assets){
        $file=Get-Item -LiteralPath (Join-Path $candidate $asset.name)
        if($file.Length -ne $asset.size -or (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant() -cne $asset.sha){throw 'Exact retained asset bytes changed during model fixture'}
      }
      AssertDraft
    }
  }
}
Write-Host 'PASS exact retained Windows model-only proof, original notice observed, private draft unchanged, no release writes'
