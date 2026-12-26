param([Parameter(Mandatory=$true)][string]$App,[Parameter(Mandatory=$true)][string]$FixtureRoot)
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -cne 'true' -or $env:FREEFALL_CI_LOOPBACK_GUARD -cne '1'){throw 'Synthetic native launcher fixture only'}
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class FreefallLauncherFixture {
  public delegate bool EnumProc(IntPtr h,IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f,IntPtr d);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder t,int n);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  [DllImport("user32.dll")] static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
  public static IntPtr[] Owned(uint pid,string title){
    var a=new List<IntPtr>();EnumWindows((h,d)=>{uint p;GetWindowThreadProcessId(h,out p);if(p==pid){var t=new StringBuilder(160);GetWindowText(h,t,t.Capacity);if(t.ToString()==title)a.Add(h);}return true;},IntPtr.Zero);return a.ToArray();
  }
  public static bool Focused(IntPtr h){return h!=IntPtr.Zero&&GetForegroundWindow()==h;}
  public static void Shortcut(){
    keybd_event(0x11,0,0,UIntPtr.Zero);keybd_event(0x10,0,0,UIntPtr.Zero);
    try{keybd_event(0x20,0,0,UIntPtr.Zero);keybd_event(0x20,0,2,UIntPtr.Zero);}
    finally{keybd_event(0x10,0,2,UIntPtr.Zero);keybd_event(0x11,0,2,UIntPtr.Zero);}
  }
}
'@
function FindOwned([int]$Owner,[string]$Title,[bool]$Visible,[int]$Seconds=30){
  $deadline=(Get-Date).AddSeconds($Seconds)
  while((Get-Date) -lt $deadline){
    $matches=@([FreefallLauncherFixture]::Owned([uint32]$Owner,$Title)|Where-Object {[FreefallLauncherFixture]::IsWindowVisible($_) -eq $Visible})
    if($matches.Count -eq 1){return [IntPtr]$matches[0]}
    if($matches.Count -gt 1){throw 'Ambiguous owned native window'}
    Start-Sleep -Milliseconds 100
  }
  throw ('Expected owned native window visibility not observed: '+$Title+' '+$Visible)
}
function FocusOwned([IntPtr]$Handle){
  [void][FreefallLauncherFixture]::SetForegroundWindow($Handle)
  $deadline=(Get-Date).AddSeconds(10)
  while((Get-Date) -lt $deadline){
    if([FreefallLauncherFixture]::Focused($Handle)){return}
    Start-Sleep -Milliseconds 100
  }
  throw 'Exact synthetic fixture foreground could not be verified'
}
function OverlayControls([IntPtr]$Handle){
  $root=[System.Windows.Automation.AutomationElement]::FromHandle($Handle)
  if(!$root){throw 'Owned command strip accessibility root missing'}
  $nodes=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $safe=@()
  foreach($n in $nodes){try{if(!$n.Current.IsOffscreen){$safe+=,[pscustomobject]@{Element=$n;Name=$n.Current.Name;Id=$n.Current.AutomationId;Enabled=$n.Current.IsEnabled;Type=$n.Current.ControlType.ProgrammaticName.Replace('ControlType.','')}}}catch{}}
  return $safe
}
$editor=$null;$appProcess=$null
$editState=Join-Path $FixtureRoot 'launcher-editor-state.txt'
try{
  $appProcess=Start-Process -FilePath $App -WorkingDirectory (Split-Path -Parent $App) -PassThru
  $main=FindOwned $appProcess.Id 'Freefall' $true 60
  Start-Sleep -Seconds 2
  if(![FreefallLauncherFixture]::PostMessage($main,0x10,[IntPtr]::Zero,[IntPtr]::Zero)){throw 'Normal owned main-window close was not delivered'}
  $null=FindOwned $appProcess.Id 'Freefall' $false 20
  $null=FindOwned $appProcess.Id 'Freefall command strip' $false 20
  $editorScript=(Resolve-Path 'desktop/windows-service-probe/fixture-editor.ps1').Path
  $editor=Start-Process -FilePath 'powershell.exe' -ArgumentList ('-NoProfile -File "'+$editorScript+'" -OutputPath "'+$editState+'"') -PassThru
  $editorWindow=FindOwned $editor.Id 'FreefallFixtureEditor' $true 30
  FocusOwned $editorWindow
  if(![FreefallLauncherFixture]::Focused($editorWindow)){throw 'Synthetic independent app did not own focus at shortcut'}
  [FreefallLauncherFixture]::Shortcut()
  $overlay=FindOwned $appProcess.Id 'Freefall command strip' $true 20
  $null=FindOwned $appProcess.Id 'Freefall' $false 10
  $deadline=(Get-Date).AddSeconds(25)
  $prompt=$null;$send=$null
  while((Get-Date) -lt $deadline){
    $controls=@(OverlayControls $overlay)
    $prompts=@($controls|Where-Object {$_.Id -ceq 'prompt' -and $_.Name -ceq 'Your task' -and $_.Enabled -and $_.Type -ceq 'Edit'})
    $sends=@($controls|Where-Object {$_.Id -ceq 'send' -and $_.Name -ceq 'Start' -and $_.Type -ceq 'Button'})
    if($prompts.Count -eq 1 -and $sends.Count -eq 1){$prompt=$prompts[0];$send=$sends[0];break}
    Start-Sleep -Milliseconds 250
  }
  if(!$prompt -or !$send){throw 'Exact command strip prompt and Start control not independently observed'}
  if($send.Enabled){throw 'Start enabled without entered task'}
  $prompt.Element.SetFocus()
  if(![FreefallLauncherFixture]::Focused($overlay)){throw 'Shortcut strip did not own keyboard focus'}
  [System.Windows.Forms.SendKeys]::SendWait('Synthetic launcher fixture only')
  $pattern=$null
  if(!$prompt.Element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern) -or ([System.Windows.Automation.ValuePattern]$pattern).Current.Value -cne 'Synthetic launcher fixture only'){throw 'Actual typed launcher prompt not independently read back'}
  $controls=@(OverlayControls $overlay)
  $send=@($controls|Where-Object {$_.Id -ceq 'send' -and $_.Name -ceq 'Start' -and $_.Type -ceq 'Button'})
  if($send.Count -ne 1 -or $send[0].Enabled){throw 'Unavailable hosted desktop/model must keep Start disabled'}
  $nextVisible=@($controls|Where-Object {$_.Id -cin @('next-command','next-prompt','next-clear') -or $_.Name -ceq 'Next command (not sent)'})
  if($nextVisible.Count){throw 'Idle hosted command strip unexpectedly exposes next-command input'}
  Write-Host 'PASS actual idle unavailable hosted strip hides next-command input; active capture/privacy unverified'
  if([IO.File]::ReadAllText($editState) -cne ''){throw 'Independent fixture editor changed during shortcut test'}
  Write-Host 'PASS actual Ctrl+Shift+Space from independent foreground editor opened owned compact command strip with main hidden; actual typed prompt and disabled Start; target editor unchanged'
  FocusOwned $editorWindow
  [FreefallLauncherFixture]::Shortcut()
  $null=FindOwned $appProcess.Id 'Freefall command strip' $false 20
  $null=FindOwned $appProcess.Id 'Freefall' $false 10
  if([IO.File]::ReadAllText($editState) -cne ''){throw 'Independent fixture editor changed during shortcut close'}
  Write-Host 'PASS second actual global shortcut closed command strip without opening main or changing fixture editor'
}finally{
  if($editor -and !$editor.HasExited){Stop-Process -Id $editor.Id -Force;[void]$editor.WaitForExit(10000)}
  if($appProcess -and !$appProcess.HasExited){Stop-Process -Id $appProcess.Id -Force;[void]$appProcess.WaitForExit(10000)}
}
