param([Parameter(Mandatory=$true)][string]$Root,[Parameter(Mandatory=$true)][string]$NewInstaller,[Parameter(Mandatory=$true)][string]$NewExpected)
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -cne 'true' -or $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_REPOSITORY -cne 'Persik1232155/freefall-UI' -or $env:GITHUB_REF -cne 'refs/heads/verify-windows-combined-installed-launcher-058'){throw 'Disposable exact Windows verification CI only'}
Remove-Item Env:GH_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:GITHUB_TOKEN -ErrorAction SilentlyContinue
$env:FREEFALL_CI_LOOPBACK_GUARD='1'
$rootPath=(Resolve-Path -LiteralPath $Root).Path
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
$fields=@{}
foreach($line in Get-Content -LiteralPath (Join-Path $NewExpected 'resources/core/CORE-BUILD.txt')){$colon=$line.IndexOf(': ');if($colon -gt 0){$fields[$line.Substring(0,$colon)]=$line.Substring($colon+2)}}
$leaf=$fields['Windows core resource']
if($leaf -cnotmatch '^w-[a-f0-9]{12}$' -or $leaf -cne ('w-'+$fields['Windows core tree SHA-256'].Substring(0,12))){throw 'Exact new runtime identity missing'}
$budget=[int]$fields['Windows installer maximum path units']
if($budget -lt 40 -or $actual.Length -gt $budget){throw 'Normal-length fixture root exceeds exact install budget'}
Write-Host ('INSTALL_PATH_BUDGET root_units='+$actual.Length+' maximum='+$budget+' longest_file='+$fields['Windows installer longest resource file units']+' longest_directory='+$fields['Windows installer longest resource directory units'])
$core=Join-Path $actual ('resources/core/'+$leaf)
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
$installerSha=(Get-FileHash -LiteralPath $NewInstaller -Algorithm SHA256).Hash.ToLowerInvariant()
$expectedExe=Join-Path $NewExpected 'freefall-desktop.exe'
$expectedExeSha=(Get-FileHash -LiteralPath $expectedExe -Algorithm SHA256).Hash.ToLowerInvariant()
$startTime=Get-Date
if(Test-Path -LiteralPath $actual){throw 'Exact clean synthetic installation path already exists'}
$configDir=Join-Path $appEnv.APPDATA 'run.freefall.desktop.community'
if(Test-Path -LiteralPath $configDir){throw 'Synthetic launcher config unexpectedly exists'}
New-Item -ItemType Directory -Path $configDir|Out-Null
[IO.File]::WriteAllText((Join-Path $configDir 'provider-settings.json'),'{"provider":"openai-compatible","model":"fixture-integrity-only","baseUrl":"http://127.0.0.1:1/v1","openCodeSync":false}',[Text.UTF8Encoding]::new($false))
Write-Host 'PASS synthetic direct model fixture staged in canonical owned Roaming; no actual model Save or secret'
$saved=@{}
try{
  Install $NewInstaller 'clean-launcher-only'
  Inspect 'clean-launcher-only' $NewExpected
  $exe=Join-Path $actual 'freefall-desktop.exe'
  if((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expectedExeSha){throw 'Exact installed shell SHA differs from newly extracted NSS shell'}
  Write-Host ('PASS actual clean installed exact NSS shell SHA256 '+$expectedExeSha)
  SetFreshOwnedWebView
  foreach($key in $appEnv.Keys){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$appEnv[$key],'Process')}
  NativeVerify 'clean-launcher-only' $true
  $client=Join-Path $core 'client/bin/freefall-windows.exe'
  $probe=@(& $client --desktop-status)
  $rc=$LASTEXITCODE
  if($rc -ne 2 -or $probe.Count -ne 1 -or $probe[0] -cne 'desktop-background-v1 unavailable elevated_token'){throw 'Hosted elevated launcher diagnostic equivalence not available; no GUI launched'}
  Write-Host 'PASS exact owned hosted elevated_token readiness; no screen capture'
  $global:LASTEXITCODE=0;$LASTEXITCODE=0
  & desktop/scripts/verify-windows-launcher.ps1 -App $exe -FixtureRoot $rootPath
  if($LASTEXITCODE){throw 'Actual installed launcher diagnostic returned error'}
  Stop-OwnedApp
  NativeVerify 'after-launcher-only' $true
  Inspect 'after-launcher-only' $NewExpected
  if((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expectedExeSha){throw 'Exact installed shell bytes changed during launcher test'}
  Write-Host 'PASS actual clean installed NSS launcher diagnostic; upgrade, tamper, model Save and active ordinary capture not claimed'
}finally{
  foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}
  Stop-OwnedApp
  if(Test-Path -LiteralPath (Join-Path $actual 'uninstall.exe') -PathType Leaf){Uninstall}
}
if((Get-FileHash -LiteralPath $NewInstaller -Algorithm SHA256).Hash.ToLowerInvariant() -cne $installerSha){throw 'Exact new installer bytes changed during launcher test'}
Write-Host ('PASS unchanged new nonrelease installer SHA256 '+$installerSha)
