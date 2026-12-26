$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -cne 'true' -or $env:GITHUB_EVENT_NAME -cne 'push' -or $env:GITHUB_REPOSITORY -cne 'Persik1232155/freefall-UI' -or $env:GITHUB_REF -cne 'refs/heads/verify-windows-combined-launcher-diag-058'){throw 'Exact compiled launcher diagnostic CI only'}
Remove-Item Env:GH_TOKEN -ErrorAction SilentlyContinue
Remove-Item Env:GITHUB_TOKEN -ErrorAction SilentlyContinue
$env:FREEFALL_CI_LOOPBACK_GUARD='1'
if((git rev-parse HEAD) -cne $env:GITHUB_SHA){throw 'Exact checkout source identity mismatch'}
$sourceBlobs=[ordered]@{
  'desktop/ui/app.js'='eeeafd189b378764082b52c505815ccb7ab99657'
  'desktop/src-tauri/src/desktop_shell.rs'='7e0749ddfdf10502a25e5da4195737ae5a8c698d'
  'desktop/src-tauri/src/runner.rs'='aaa5e372d1a6c93d34c1717ab956b3f2df3863e4'
  'desktop/ui/overlay.js'='2d675ed3ea179b7baf10142f3a08496f2b410f06'
  'desktop/ui/overlay.css'='7499e9dce56fa60729863c8895bb2c0629067121'
  'desktop/ui/overlay.html'='339284b04e530f2d27f4a92a322fcf1da37f8635'
  'desktop/ui/expense.js'='c42e1eb5f0f463ef794e9da865a2b2401aaa19e4'
}
foreach($entry in $sourceBlobs.GetEnumerator()){
  if((git rev-parse "HEAD:$($entry.Key)") -cne $entry.Value){throw 'Exact combined product source blob mismatch'}
  git diff --exit-code -- $entry.Key
  if($LASTEXITCODE){throw 'Exact combined product worktree changed'}
}
Write-Host ('PASS exact combined launcher product source '+$env:GITHUB_SHA)
$rootPath=Join-Path $env:RUNNER_TEMP ('ff-launch-diag-'+[guid]::NewGuid().ToString('N').Substring(0,8))
New-Item -ItemType Directory -Path $rootPath|Out-Null
$actual=Join-Path $rootPath 'Freefall Launcher Fixture'
$fixtureHome=Join-Path $rootPath 'fixture-home'
New-Item -ItemType Directory -Path $actual,$fixtureHome|Out-Null
$appEnv=@{
  HOME=$fixtureHome
  USERPROFILE=$fixtureHome
  XDG_CONFIG_HOME=(Join-Path $fixtureHome 'config')
  XDG_DATA_HOME=(Join-Path $fixtureHome 'data')
  XDG_CACHE_HOME=(Join-Path $fixtureHome 'cache')
  XDG_STATE_HOME=(Join-Path $fixtureHome 'state')
  APPDATA=(Join-Path $fixtureHome 'AppData/Roaming')
  LOCALAPPDATA=(Join-Path $fixtureHome 'AppData/Local')
  WEBVIEW2_USER_DATA_FOLDER=(Join-Path $fixtureHome ('webview-'+[guid]::NewGuid().ToString('N')))
}
foreach($dir in $appEnv.Values){New-Item -ItemType Directory -Force $dir|Out-Null}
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
$sourceCore=(Resolve-Path 'desktop/src-tauri/resources/core').Path
$sourceCompanion=(Resolve-Path 'desktop/src-tauri/resources/opencode-companion').Path
$compiled=(Resolve-Path 'desktop/src-tauri/target/release/freefall-desktop.exe').Path
$manifest=(Resolve-Path -LiteralPath $env:FREEFALL_OPENCODE_MANIFEST).Path
$fields=@{}
foreach($line in Get-Content -LiteralPath (Join-Path $sourceCore 'CORE-BUILD.txt')){$colon=$line.IndexOf(': ');if($colon -gt 0){$fields[$line.Substring(0,$colon)]=$line.Substring($colon+2)}}
$tree=$fields['Windows core tree SHA-256'];$leaf=$fields['Windows core resource'];$count=[int]$fields['Windows core files'];$budget=[int]$fields['Windows installer maximum path units']
if($tree -cnotmatch '^[a-f0-9]{64}$' -or $leaf -cne ('w-'+$tree.Substring(0,12)) -or $count -lt 1 -or $count -gt 2545 -or $budget -lt 40 -or $actual.Length -gt $budget -or $fields['Expense accounting patch SHA-256'] -cne '88078e5e31d55fee1c0f2d6ac4de7e243a257e8c6f49e116bd2538252ba6a842'){throw 'Exact launcher source runtime provenance invalid'}
$ownedCore=Join-Path $actual 'resources/core'
New-Item -ItemType Directory -Path $ownedCore|Out-Null
$ownedCompanion=Join-Path $actual 'resources/opencode-companion'
$exe=Join-Path $actual 'freefall-desktop.exe'
Copy-Item -LiteralPath $compiled -Destination $exe
Copy-Item -LiteralPath (Join-Path $sourceCore $leaf) -Destination (Join-Path $ownedCore $leaf) -Recurse
foreach($name in @('CORE-BUILD.txt','WINDOWS-CORE-SHA256')){Copy-Item -LiteralPath (Join-Path $sourceCore $name) -Destination (Join-Path $ownedCore $name)}
Copy-Item -LiteralPath $sourceCompanion -Destination $ownedCompanion -Recurse
python -I -c "import hashlib,importlib.util,pathlib,sys; source,owned,compiled,copy,leaf,tree,count=sys.argv[1:]; source,owned,compiled,copy=map(pathlib.Path,(source,owned,compiled,copy)); spec=importlib.util.spec_from_file_location('prepare',pathlib.Path('desktop/scripts/prepare-windows-core.py').resolve()); p=importlib.util.module_from_spec(spec); spec.loader.exec_module(p); assert p.tree_digest(source/leaf)==p.tree_digest(owned/leaf)==(tree,int(count)); assert all((source/n).read_bytes()==(owned/n).read_bytes() for n in ('CORE-BUILD.txt','WINDOWS-CORE-SHA256')); raw=compiled.read_bytes(); assert copy.read_bytes()==raw and b'__TAURI_BUNDLE_TYPE_VAR_UNK' in raw; print('PASS exact staged and owned runtime tree, provenance and unbundled compiled shell SHA256',hashlib.sha256(raw).hexdigest())" "$sourceCore" "$ownedCore" "$compiled" "$exe" "$leaf" "$tree" "$count"
if($LASTEXITCODE){throw 'Exact compiled launcher owned layout verification failed'}
python desktop/scripts/verify-opencode-companion-windows.py "$ownedCompanion" "$manifest"
if($LASTEXITCODE){throw 'Exact owned launcher companion verification failed'}
Write-Host 'PASS exact source-layout resources; unbundled UNK shell only, NSIS NSS/install gates not claimed'
$configDir=Join-Path $appEnv.APPDATA 'run.freefall.desktop.community'
if(Test-Path -LiteralPath $configDir){throw 'Synthetic launcher config unexpectedly exists'}
New-Item -ItemType Directory -Path $configDir|Out-Null
$config=Join-Path $configDir 'provider-settings.json'
[IO.File]::WriteAllText($config,'{"provider":"openai-compatible","model":"fixture-integrity-only","baseUrl":"http://127.0.0.1:1/v1","openCodeSync":false}',[Text.UTF8Encoding]::new($false))
Write-Host 'PASS synthetic direct model fixture staged in owned canonical Roaming; no actual model Save or secret'
$saved=@{}
try{
  foreach($key in $appEnv.Keys){$saved[$key]=[Environment]::GetEnvironmentVariable($key,'Process');[Environment]::SetEnvironmentVariable($key,$appEnv[$key],'Process')}
  $pre=Start-Process -FilePath $exe -ArgumentList '--verify-installed-runtime' -WorkingDirectory $actual -PassThru
  if(!$pre.WaitForExit(60000)){Stop-Process -Id $pre.Id -Force;throw 'Exact owned compiled native verifier timeout'}
  if($pre.ExitCode -ne 0){throw 'Exact owned compiled native verifier rejected resource layout'}
  Write-Host 'PASS actual owned compiled shell native runtime verifier exit0'
  $client=Join-Path (Join-Path $ownedCore $leaf) 'client/bin/freefall-windows.exe'
  $probe=@(& $client --desktop-status)
  $rc=$LASTEXITCODE
  if($rc -ne 2 -or $probe.Count -ne 1 -or $probe[0] -cne 'desktop-background-v1 unavailable elevated_token'){throw 'Hosted elevated launcher diagnostic equivalence not available; no GUI launched'}
  Write-Host 'PASS exact owned hosted elevated_token readiness; no screen capture'
  $global:LASTEXITCODE=0;$LASTEXITCODE=0
  & desktop/scripts/verify-windows-launcher.ps1 -App $exe -FixtureRoot $rootPath
  if($LASTEXITCODE){throw 'Actual compiled launcher diagnostic returned error'}
}finally{foreach($key in $saved.Keys){[Environment]::SetEnvironmentVariable($key,$saved[$key],'Process')}}
if((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -cne (Get-FileHash -LiteralPath $compiled -Algorithm SHA256).Hash){throw 'Owned compiled shell bytes changed during launcher diagnostic'}
Write-Host 'PASS actual compiled source launcher diagnostic; no NSIS/package/upload/release/ordinary active privacy claim'
