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
function NextIdleEvidence([IntPtr]$Handle){
  $root=[System.Windows.Automation.AutomationElement]::FromHandle($Handle)
  if(!$root){throw 'Owned command strip accessibility root missing'}
  $rb=$root.Current.BoundingRectangle
  $nodes=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $total=0;$offscreen=0;$visibleFlag=0;$positive=0;$intersects=0;$enabledEdit=0;$ownedCenterHit=0;$unavailable=0
  $promptIds=0;$sectionIds=0;$clearIds=0;$labels=0
  foreach($n in $nodes){
    $isNext=$false
    try{
      $id=$n.Current.AutomationId;$name=$n.Current.Name
      if($id -cnotin @('next-command','next-prompt','next-clear') -and $name -cne 'Next command (not sent)'){continue}
      $isNext=$true;$total++
      if($id -ceq 'next-prompt'){$promptIds++}
      if($id -ceq 'next-command'){$sectionIds++}
      if($id -ceq 'next-clear'){$clearIds++}
      if($name -ceq 'Next command (not sent)'){$labels++}
      if($n.Current.IsOffscreen){$offscreen++}else{$visibleFlag++}
      if($n.Current.ControlType -eq [System.Windows.Automation.ControlType]::Edit -and $n.Current.IsEnabled){$enabledEdit++}
      $b=$n.Current.BoundingRectangle
      if($b.Width -gt 0 -and $b.Height -gt 0){
        $positive++
        if($rb.Width -gt 0 -and $rb.Height -gt 0 -and $rb.IntersectsWith($b)){
          $intersects++
          $point=[System.Windows.Point]::new($b.X+$b.Width/2,$b.Y+$b.Height/2)
          if($rb.Contains($point)){
            $hit=[System.Windows.Automation.AutomationElement]::FromPoint($point)
            $walk=[System.Windows.Automation.TreeWalker]::RawViewWalker;$rid=$n.GetRuntimeId() -join ','
            for($i=0;$i -lt 32 -and $hit;$i++){if(($hit.GetRuntimeId() -join ',') -ceq $rid){$ownedCenterHit++;break};$hit=$walk.GetParent($hit)}
          }
        }
      }
    }catch{if($isNext){$unavailable++}}
  }
  Write-Host ('LAUNCHER_NEXT_IDLE_AX total='+$total+' offscreen='+$offscreen+' not_offscreen='+$visibleFlag+' positive='+$positive+' intersects_owned='+$intersects+' enabled_edit='+$enabledEdit+' owned_center_hit='+$ownedCenterHit+' unavailable='+$unavailable+' prompt_id='+$promptIds+' section_id='+$sectionIds+' clear_id='+$clearIds+' exact_label='+$labels)
}
function LauncherPhase([string]$Phase){$script:LauncherPhase=$Phase;Write-Host ('LAUNCHER_PHASE '+$Phase)}
$editor=$null;$appProcess=$null
$editState=Join-Path $FixtureRoot 'launcher-editor-state.txt'
try{
  LauncherPhase 'app_start'
  $appProcess=Start-Process -FilePath $App -WorkingDirectory (Split-Path -Parent $App) -PassThru
  $main=FindOwned $appProcess.Id 'Freefall' $true 60
  LauncherPhase 'main_visible'
  Start-Sleep -Seconds 2
  if(![FreefallLauncherFixture]::PostMessage($main,0x10,[IntPtr]::Zero,[IntPtr]::Zero)){throw 'Normal owned main-window close was not delivered'}
  $null=FindOwned $appProcess.Id 'Freefall' $false 20
  $null=FindOwned $appProcess.Id 'Freefall command strip' $false 20
  LauncherPhase 'main_and_overlay_hidden'
  $editorScript=(Resolve-Path 'desktop/windows-service-probe/fixture-editor.ps1').Path
  $editor=Start-Process -FilePath 'powershell.exe' -ArgumentList ('-NoProfile -File "'+$editorScript+'" -OutputPath "'+$editState+'"') -PassThru
  $editorWindow=FindOwned $editor.Id 'FreefallFixtureEditor' $true 30
  FocusOwned $editorWindow
  if(![FreefallLauncherFixture]::Focused($editorWindow)){throw 'Synthetic independent app did not own focus at shortcut'}
  LauncherPhase 'independent_editor_foreground'
  [FreefallLauncherFixture]::Shortcut()
  $overlay=FindOwned $appProcess.Id 'Freefall command strip' $true 20
  $null=FindOwned $appProcess.Id 'Freefall' $false 10
  LauncherPhase 'shortcut_overlay_open_main_hidden'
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
  LauncherPhase 'prompt_and_initial_disabled_start'
  $prompt.Element.SetFocus()
  if(![FreefallLauncherFixture]::Focused($overlay)){throw 'Shortcut strip did not own keyboard focus'}
  LauncherPhase 'owned_overlay_keyboard_focus'
  [System.Windows.Forms.SendKeys]::SendWait('Synthetic launcher fixture only')
  $pattern=$null
  if(!$prompt.Element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern) -or ([System.Windows.Automation.ValuePattern]$pattern).Current.Value -cne 'Synthetic launcher fixture only'){throw 'Actual typed launcher prompt not independently read back'}
  LauncherPhase 'typed_prompt_exact_readback'
  $controls=@(OverlayControls $overlay)
  $send=@($controls|Where-Object {$_.Id -ceq 'send' -and $_.Name -ceq 'Start' -and $_.Type -ceq 'Button'})
  if($send.Count -ne 1 -or $send[0].Enabled){throw 'Unavailable hosted desktop/model must keep Start disabled'}
  LauncherPhase 'typed_start_disabled'
  NextIdleEvidence $overlay
  LauncherPhase 'next_idle_ax_observed'
  $nextVisible=@($controls|Where-Object {$_.Id -cin @('next-command','next-prompt','next-clear') -or $_.Name -ceq 'Next command (not sent)'})
  if($nextVisible.Count){throw 'Idle hosted command strip unexpectedly exposes next-command input'}
  Write-Host 'PASS actual idle unavailable hosted strip hides next-command input; active capture/privacy unverified'
  LauncherPhase 'next_idle_absence_gate_pass'
  if([IO.File]::ReadAllText($editState) -cne ''){throw 'Independent fixture editor changed during shortcut test'}
  Write-Host 'PASS actual Ctrl+Shift+Space from independent foreground editor opened owned compact command strip with main hidden; actual typed prompt and disabled Start; target editor unchanged'
  LauncherPhase 'first_shortcut_complete'
  FocusOwned $editorWindow
  LauncherPhase 'independent_editor_foreground_again'
  [FreefallLauncherFixture]::Shortcut()
  $null=FindOwned $appProcess.Id 'Freefall command strip' $false 20
  $null=FindOwned $appProcess.Id 'Freefall' $false 10
  LauncherPhase 'second_shortcut_hidden'
  if([IO.File]::ReadAllText($editState) -cne ''){throw 'Independent fixture editor changed during shortcut close'}
  Write-Host 'PASS second actual global shortcut closed command strip without opening main or changing fixture editor'
}catch{
  $known=[ordered]@{
    ambiguous_window='Ambiguous owned native window'
    foreground='Exact synthetic fixture foreground could not be verified'
    ax_root='Owned command strip accessibility root missing'
    close_delivery='Normal owned main-window close was not delivered'
    editor_focus='Synthetic independent app did not own focus at shortcut'
    controls='Exact command strip prompt and Start control not independently observed'
    initial_start='Start enabled without entered task'
    overlay_focus='Shortcut strip did not own keyboard focus'
    typed_readback='Actual typed launcher prompt not independently read back'
    typed_start='Unavailable hosted desktop/model must keep Start disabled'
    idle_next='Idle hosted command strip unexpectedly exposes next-command input'
    editor_changed='Independent fixture editor changed during shortcut test'
    editor_changed_close='Independent fixture editor changed during shortcut close'
  }
  $category='unexpected'
  foreach($k in $known.Keys){if($_.Exception.Message -ceq $known[$k]){$category=$k;break}}
  if($_.Exception.Message.StartsWith('Expected owned native window visibility not observed:',[StringComparison]::Ordinal)){$category='window_visibility_timeout'}
  $phase=if($script:LauncherPhase){$script:LauncherPhase}else{'before_app'}
  Write-Host ('ACTUAL_LAUNCHER_DIAGNOSTIC category='+$category+' phase='+$phase+' exception_type='+$_.Exception.GetType().Name+' source_line='+[int]$_.InvocationInfo.ScriptLineNumber)
  throw 'Actual owned launcher diagnostic failed'
}finally{
  if($editor -and !$editor.HasExited){Stop-Process -Id $editor.Id -Force;[void]$editor.WaitForExit(10000)}
  if($appProcess -and !$appProcess.HasExited){Stop-Process -Id $appProcess.Id -Force;[void]$appProcess.WaitForExit(10000)}
}
