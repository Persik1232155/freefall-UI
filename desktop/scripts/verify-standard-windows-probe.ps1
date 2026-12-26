param([Parameter(Mandatory=$true)][string]$Client)
$ErrorActionPreference='Stop'
try {
  $env:TEMP=Split-Path -Parent $PSCommandPath
  $env:TMP=$env:TEMP
  $canary=Join-Path $env:TEMP ('owned-temp-'+[guid]::NewGuid().ToString('N'))
  [IO.File]::WriteAllText($canary,'fixture')
  Remove-Item -LiteralPath $canary -Force
  Write-Output 'STANDARD_FIXTURE_CHILD_STARTED'
}catch{Write-Output 'STANDARD_FIXTURE_CHILD_ERROR synthetic_temp_unavailable';exit 3}
try {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class FreefallOrdinaryToken {
 [DllImport("kernel32.dll")] static extern IntPtr GetCurrentProcess();
 [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
 [DllImport("advapi32.dll",SetLastError=true)] static extern bool OpenProcessToken(IntPtr h,uint access,out IntPtr t);
 [DllImport("advapi32.dll",SetLastError=true)] static extern bool GetTokenInformation(IntPtr t,int cls,out int v,int len,out int n);
 public static int Info(int cls) {
   IntPtr t;
   if(!OpenProcessToken(GetCurrentProcess(),8,out t))return -1;
   try{int v,n;if(!GetTokenInformation(t,cls,out v,4,out n)||n!=4)return -1;return v;}
   finally{CloseHandle(t);}
 }
}
"@
}catch{Write-Output 'STANDARD_FIXTURE_CHILD_ERROR add_type_failed';exit 3}
$id=[Security.Principal.WindowsIdentity]::GetCurrent()
$principal=[Security.Principal.WindowsPrincipal]::new($id)
$admin=$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$elevated=[FreefallOrdinaryToken]::Info(20)
$uiAccess=[FreefallOrdinaryToken]::Info(26)
$session=[FreefallOrdinaryToken]::Info(12)
if($admin -or $elevated -ne 0 -or $uiAccess -ne 0 -or $session -le 0){
  Write-Output 'STANDARD_FIXTURE_TOKEN invalid_or_noninteractive'
  exit 2
}
Write-Output 'STANDARD_FIXTURE_TOKEN administrator=false elevated=0 uiAccess=0 interactive_session_nonzero=true'
$out=@(& $Client --desktop-status)
$code=$LASTEXITCODE
if($out.Count -ne 1){Write-Output 'STANDARD_FIXTURE_PROBE invalid_output';exit 2}
$line=[string]$out[0]
if($code -eq 0 -and $line -ceq 'desktop-background-v1 available'){Write-Output 'STANDARD_FIXTURE_PROBE ready';exit 0}
if($code -eq 2 -and $line -cmatch '^desktop-background-v1 unavailable (windows_initialization_failed|desktop_station_unavailable|desktop_locked_or_secure|token_unverified|elevated_token|uiaccess_token|session_unavailable|integrity_unsupported|capture_initialization_failed|display_count_unsupported|capture_geometry_unavailable)$'){
  Write-Output ('STANDARD_FIXTURE_PROBE '+$Matches[1]);exit 2
}
Write-Output 'STANDARD_FIXTURE_PROBE invalid_protocol'
exit 2
