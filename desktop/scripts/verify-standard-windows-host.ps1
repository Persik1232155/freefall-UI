$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -cne 'true'){throw 'Only disposable hosted Windows CI'}
$root=Join-Path ([Environment]::GetFolderPath('CommonDocuments')) ('FreefallStandardFixture-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root|Out-Null
$user='ffqa'+[guid]::NewGuid().ToString('N').Substring(0,12)
$secret=('Aa1!'+[Convert]::ToBase64String([Security.Cryptography.RandomNumberGenerator]::GetBytes(32)))
$secure=ConvertTo-SecureString $secret -AsPlainText -Force
$secret=$null
$created=$false
$process=$null
$sid=$null
try{
  New-LocalUser -Name $user -Password $secure -Description 'Disposable Freefall standard account check'|Out-Null
  $created=$true
  $sid=(Get-LocalUser -Name $user).SID
  $users=Get-LocalGroup -SID 'S-1-5-32-545'
  if(!(@(Get-LocalGroupMember -Group $users|Where-Object {$_.SID -eq $sid}).Count)){Add-LocalGroupMember -Group $users -Member $user}
  $admins=Get-LocalGroup -SID 'S-1-5-32-544'
  if(@(Get-LocalGroupMember -Group $admins|Where-Object {$_.SID -eq $sid}).Count){throw 'Synthetic account unexpectedly administrator'}
  $client=Join-Path $root 'freefall-windows.exe'
  Copy-Item -LiteralPath $env:FREEFALL_STANDARD_CLIENT -Destination $client
  if((Get-FileHash -LiteralPath $client -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $env:FREEFALL_STANDARD_CLIENT -Algorithm SHA256).Hash){throw 'Exact client copy mismatch'}
  $script=Join-Path $root 'standard-probe.ps1'
  Copy-Item 'desktop/scripts/verify-standard-windows-probe.ps1' $script
  $stdout=Join-Path $env:RUNNER_TEMP ('ff-ordinary-'+[guid]::NewGuid().ToString('N')+'.out')
  $stderr=$stdout+'.err'
  $cred=[pscredential]::new(('.\'+$user),$secure)
  try {
    $process=Start-Process -FilePath (Join-Path $env:SystemRoot 'System32/WindowsPowerShell/v1.0/powershell.exe') -Credential $cred -LoadUserProfile -ArgumentList ('-NoProfile -NonInteractive -File "'+$script+'" -Client "'+$client+'"') -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
  } catch {
    Write-Host ('STANDARD_FIXTURE_LAUNCH refused_type='+$_.Exception.GetType().Name)
    throw 'Normal documented standard-account secondary logon could not launch in hosted desktop; no ACL or security changes'
  }
  if(!$process.WaitForExit(60000)){throw 'Standard-account probe did not exit within deadline'}
  $proof=@(Get-Content -LiteralPath $stdout)
  Write-Host ('STANDARD_FIXTURE_CHILD_EXIT '+$process.ExitCode)
  foreach($line in $proof){if($line -cmatch '^STANDARD_FIXTURE_CHILD_(STARTED|ERROR (synthetic_temp_unavailable|add_type_failed))
  $token=@($proof|Where-Object {$_ -ceq 'STANDARD_FIXTURE_TOKEN administrator=false elevated=0 uiAccess=0 interactive_session_nonzero=true'})
  $status=@($proof|Where-Object {$_ -cmatch '^STANDARD_FIXTURE_PROBE (ready|windows_initialization_failed|desktop_station_unavailable|desktop_locked_or_secure|token_unverified|elevated_token|uiaccess_token|session_unavailable|integrity_unsupported|capture_initialization_failed|display_count_unsupported|capture_geometry_unavailable|invalid_output|invalid_protocol)$'})
  if($token.Count -ne 1){Write-Host 'STANDARD_FIXTURE_TOKEN not_attested';throw 'No independent ordinary token proof'}
  Write-Host $token[0]
  if($status.Count -ne 1){Write-Host 'STANDARD_FIXTURE_PROBE not_attested';throw 'No exact native probe receipt'}
  Write-Host $status[0]
  if($status[0] -cne 'STANDARD_FIXTURE_PROBE ready' -or $process.ExitCode -ne 0){throw 'Ordinary standard account is not permitted on actual hosted desktop; no security changes'}
  Write-Host 'PASS actual ordinary standard account readiness (no screen capture or inference)'
} finally {
  if($process -and !$process.HasExited){Stop-Process -Id $process.Id -Force;[void]$process.WaitForExit(10000)}
  if($created){
    Remove-LocalUser -Name $user
    if($sid){
      $profile=@(Get-CimInstance Win32_UserProfile -Filter ("SID='"+$sid.Value+"'") -ErrorAction SilentlyContinue)
      foreach($p in $profile){if(!$p.Loaded -and $p.SID -ceq $sid.Value){Remove-CimInstance -InputObject $p -ErrorAction SilentlyContinue}}
    }
  }
  if(Test-Path -LiteralPath $root){Remove-Item -LiteralPath $root -Recurse -Force}
  if($stdout -and (Test-Path -LiteralPath $stdout)){Remove-Item -LiteralPath $stdout -Force}
  if($stderr -and (Test-Path -LiteralPath $stderr)){Remove-Item -LiteralPath $stderr -Force}
}
){Write-Host $line}}
  $errorText=[string](Get-Content -LiteralPath $stderr -Raw)
  if($errorText -match 'execution policy|running scripts is disabled'){Write-Host 'STANDARD_FIXTURE_CHILD_STDERR execution_policy'}
  elseif($errorText -match 'access.*denied|unauthorized'){Write-Host 'STANDARD_FIXTURE_CHILD_STDERR access_denied'}
  elseif($errorText -match 'cannot find|does not exist'){Write-Host 'STANDARD_FIXTURE_CHILD_STDERR path_unavailable'}
  elseif($errorText -match 'Add-Type'){Write-Host 'STANDARD_FIXTURE_CHILD_STDERR add_type'}
  elseif($errorText){Write-Host 'STANDARD_FIXTURE_CHILD_STDERR other'}
  $token=@($proof|Where-Object {$_ -ceq 'STANDARD_FIXTURE_TOKEN administrator=false elevated=0 uiAccess=0 interactive_session_nonzero=true'})
  $status=@($proof|Where-Object {$_ -cmatch '^STANDARD_FIXTURE_PROBE (ready|windows_initialization_failed|desktop_station_unavailable|desktop_locked_or_secure|token_unverified|elevated_token|uiaccess_token|session_unavailable|integrity_unsupported|capture_initialization_failed|display_count_unsupported|capture_geometry_unavailable|invalid_output|invalid_protocol)$'})
  if($token.Count -ne 1){Write-Host 'STANDARD_FIXTURE_TOKEN not_attested';throw 'No independent ordinary token proof'}
  Write-Host $token[0]
  if($status.Count -ne 1){Write-Host 'STANDARD_FIXTURE_PROBE not_attested';throw 'No exact native probe receipt'}
  Write-Host $status[0]
  if($status[0] -cne 'STANDARD_FIXTURE_PROBE ready' -or $process.ExitCode -ne 0){throw 'Ordinary standard account is not permitted on actual hosted desktop; no security changes'}
  Write-Host 'PASS actual ordinary standard account readiness (no screen capture or inference)'
} finally {
  if($process -and !$process.HasExited){Stop-Process -Id $process.Id -Force;[void]$process.WaitForExit(10000)}
  if($created){
    Remove-LocalUser -Name $user
    if($sid){
      $profile=@(Get-CimInstance Win32_UserProfile -Filter ("SID='"+$sid.Value+"'") -ErrorAction SilentlyContinue)
      foreach($p in $profile){if(!$p.Loaded -and $p.SID -ceq $sid.Value){Remove-CimInstance -InputObject $p -ErrorAction SilentlyContinue}}
    }
  }
  if(Test-Path -LiteralPath $root){Remove-Item -LiteralPath $root -Recurse -Force}
  if($stdout -and (Test-Path -LiteralPath $stdout)){Remove-Item -LiteralPath $stdout -Force}
  if($stderr -and (Test-Path -LiteralPath $stderr)){Remove-Item -LiteralPath $stderr -Force}
}
