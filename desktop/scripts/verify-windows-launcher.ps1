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
function LauncherReadyClick([int]$TargetPid,[string]$Name,[string]$Id,[DateTime]$Deadline){
  $allowed=@{'Diagnostics'='nav-diagnostics';'Copy report'='copy-diagnostics'}
  if(!$allowed.ContainsKey($Name) -or $Id -cne $allowed[$Name]){throw 'Startup receipt action not allowlisted'}
  while([DateTime]::UtcNow -lt $Deadline){
    $snap=& powershell.exe -NoProfile -File $script:ReadyDriver -TargetPid $TargetPid -Operation snapshot 2>$null
    if($LASTEXITCODE -ne 0){Start-Sleep -Milliseconds 400;continue}
    try{$ui=$snap|ConvertFrom-Json}catch{Start-Sleep -Milliseconds 400;continue}
    $c=@($ui.controls|Where-Object {$_.Enabled -and $_.Id -ceq $Id -and $_.Name -ceq $Name -and $_.Type -ceq 'Button' -and $_.Bounds[2] -ge 2 -and $_.Bounds[3] -ge 2})
    $r=@($c|ForEach-Object {$_.Bounds -join ','}|Sort-Object -Unique)
    if($c.Count -lt 1 -or $r.Count -ne 1){Start-Sleep -Milliseconds 400;continue}
    $reply=& powershell.exe -NoProfile -File $script:ReadyDriver -TargetPid $TargetPid -Operation click -Name $Name -Type Button -AutomationId $Id -ExactBounds $r[0] 2>&1
    if($LASTEXITCODE -ne 0){Start-Sleep -Milliseconds 400;continue}
    try{$receipt=$reply|ConvertFrom-Json}catch{throw 'Startup physical action receipt invalid'}
    if(!$receipt.ok -or $receipt.operation -cne 'click' -or $receipt.name -cne $Name -or $receipt.id -cne $Id -or $receipt.type -cne 'Button' -or $receipt.method -cne 'HitTestedNavClick' -or ($receipt.bounds -join ',') -cne $r[0]){throw 'Startup physical action receipt invalid'}
    Write-Host ('LAUNCHER_READY_PHYSICAL_ACTION id='+$Id+' candidates='+$c.Count)
    return
  }
  throw 'Startup physical action not verified'
}
function LauncherReadyReceipt([int]$TargetPid,[DateTime]$Deadline){
  $sentinel='FREEFALL_NATIVE_LAUNCHER_READY_'+[guid]::NewGuid().ToString('N')
  Set-Clipboard -Value $sentinel -ErrorAction Stop
  if((Get-Clipboard -Raw -ErrorAction Stop) -cne $sentinel){throw 'Startup clipboard sentinel not established'}
  LauncherReadyClick $TargetPid 'Copy report' 'copy-diagnostics' $Deadline
  $copyDeadline=[DateTime]::UtcNow.AddSeconds(15)
  if($copyDeadline -gt $Deadline){$copyDeadline=$Deadline}
  while([DateTime]::UtcNow -lt $copyDeadline){
    try{$raw=Get-Clipboard -Raw -ErrorAction Stop}catch{Start-Sleep -Milliseconds 250;continue}
    if($null -eq $raw -or $raw -isnot [string] -or $raw -ceq $sentinel){Start-Sleep -Milliseconds 250;continue}
    if($raw.Length -gt 16384){throw 'Startup report invalid'}
    $lines=@($raw -split '\r?\n')
    if($lines.Count -lt 3 -or $lines[0] -cne 'Freefall Desktop 0.5.8'){Start-Sleep -Milliseconds 250;continue}
    $hotkeys=@($lines|Where-Object {$_.StartsWith('Global shortcut registered: ',[StringComparison]::Ordinal)})
    $background=@($lines|Where-Object {$_.StartsWith('Desktop background: ',[StringComparison]::Ordinal)})
    $active=@($lines|Where-Object {$_.StartsWith('Task active: ',[StringComparison]::Ordinal)})
    if($hotkeys.Count -gt 1 -or $background.Count -gt 1 -or $active.Count -gt 1){throw 'Startup report ambiguous'}
    if($hotkeys.Count -ne 1 -or $background.Count -ne 1 -or $active.Count -ne 1){Start-Sleep -Milliseconds 250;continue}
    if($hotkeys[0] -cnotin @('Global shortcut registered: yes','Global shortcut registered: no') -or $background[0] -cnotmatch '^Desktop background: [a-z0-9_]{1,64}$' -or $active[0] -cnotin @('Task active: yes','Task active: no','Task active: unknown')){throw 'Startup report invalid'}
    $registered=$hotkeys[0] -ceq 'Global shortcut registered: yes'
    $elevated=$background[0] -ceq 'Desktop background: elevated_token'
    $inactive=$active[0] -ceq 'Task active: no'
    Write-Host ('LAUNCHER_READY_RECEIPT registered='+$registered+' elevated_token='+$elevated+' inactive='+$inactive)
    if($active[0] -ceq 'Task active: yes' -or $background[0] -ceq 'Desktop background: ready'){throw 'Startup report unsafe readiness'}
    return ($registered -and $elevated -and $inactive)
  }
  throw 'Startup fresh clipboard report not observed'
}
function WaitLauncherReady([int]$TargetPid){
  $prior=Get-Clipboard -Raw -ErrorAction Stop
  try{
    $deadline=[DateTime]::UtcNow.AddSeconds(90)
    LauncherPhase 'startup_diagnostics_open'
    LauncherReadyClick $TargetPid 'Diagnostics' 'nav-diagnostics' $deadline
    LauncherPhase 'startup_readiness_receipts'
    for($attempt=0;$attempt -lt 8 -and [DateTime]::UtcNow -lt $deadline;$attempt++){
      if(LauncherReadyReceipt $TargetPid $deadline){Write-Host 'PASS actual owned Diagnostics+Copy report confirms registered shortcut, elevated_token and inactive task before normal close';return}
      Start-Sleep -Milliseconds 1000
    }
    throw 'Startup registered shortcut and exact unavailable readiness not observed'
  }finally{Set-Clipboard -Value ([string]$prior) -ErrorAction Stop}
}
function OwnedVisibilityEvidence([System.Diagnostics.Process]$Process){
  $alive=$false;$mainVisible=0;$mainHidden=0;$overlayVisible=0;$overlayHidden=0
  if($Process){
    $Process.Refresh();$alive=!$Process.HasExited
    if($alive){
      foreach($h in [FreefallLauncherFixture]::Owned([uint32]$Process.Id,'Freefall')){if([FreefallLauncherFixture]::IsWindowVisible($h)){$mainVisible++}else{$mainHidden++}}
      foreach($h in [FreefallLauncherFixture]::Owned([uint32]$Process.Id,'Freefall command strip')){if([FreefallLauncherFixture]::IsWindowVisible($h)){$overlayVisible++}else{$overlayHidden++}}
    }
  }
  Write-Host ('LAUNCHER_OWNED_VISIBILITY alive='+$alive+' main_visible='+$mainVisible+' main_hidden='+$mainHidden+' overlay_visible='+$overlayVisible+' overlay_hidden='+$overlayHidden)
}
function LauncherPromptEvidence([IntPtr]$Handle,[string]$Expected){
  $result=[pscustomobject]@{count=0;focus=$false;root=$false;foreground=$false;pattern=$false;length=-1;exact=$false;prefix=$false;empty=$false;element=$null}
  try{
    $result.foreground=[FreefallLauncherFixture]::Focused($Handle) -and [FreefallLauncherFixture]::IsWindowVisible($Handle)
    $found=@(OverlayControls $Handle|Where-Object {$_.Id -ceq 'prompt' -and $_.Name -ceq 'Your task' -and $_.Enabled -and $_.Type -ceq 'Edit'})
    $result.count=$found.Count
    if($found.Count -ne 1){return $result}
    $element=$found[0].Element
    $root=[System.Windows.Automation.AutomationElement]::FromHandle($Handle)
    $rid=$element.GetRuntimeId() -join ',';$rootId=$root.GetRuntimeId() -join ','
    $walk=[System.Windows.Automation.TreeWalker]::RawViewWalker
    $current=[System.Windows.Automation.AutomationElement]::FocusedElement
    for($i=0;$i -lt 32 -and $current;$i++){
      $id=$current.GetRuntimeId() -join ','
      if($id -ceq $rid){$result.focus=$true}
      if($id -ceq $rootId){$result.root=$true;break}
      $current=$walk.GetParent($current)
    }
    $pattern=$null
    if($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern)){
      $value=([System.Windows.Automation.ValuePattern]$pattern).Current.Value
      if($value -is [string]){
        $result.pattern=$true;$result.length=$value.Length;$result.empty=$value.Length -eq 0
        $result.exact=$value -ceq $Expected
        $result.prefix=$Expected.StartsWith($value,[StringComparison]::Ordinal)
      }
    }
    $result.element=$element
  }catch{}
  return $result
}
function LauncherPromptStaticEvidence([string]$Stage,$Evidence){
  Write-Host ('LAUNCHER_PROMPT_EVIDENCE stage='+$Stage+' count='+$Evidence.count+' foreground='+$Evidence.foreground+' edit_focus='+$Evidence.focus+' owned_root='+$Evidence.root+' pattern='+$Evidence.pattern+' length='+$Evidence.length+' exact='+$Evidence.exact+' prefix='+$Evidence.prefix+' empty='+$Evidence.empty)
}
function TypeLauncherPromptOnce([IntPtr]$Handle){
  $expected='Synthetic launcher fixture only'
  $deadline=[DateTime]::UtcNow.AddSeconds(12)
  $initial=$null;$focusAttempted=$false
  while([DateTime]::UtcNow -lt $deadline){
    $initial=LauncherPromptEvidence $Handle $expected
    if($initial.count -eq 1 -and $initial.foreground -and $initial.pattern){
      if(!$initial.empty){throw 'Owned launcher prompt not initially empty'}
      if($initial.focus -and $initial.root){break}
      if(!$focusAttempted -and $initial.element){$focusAttempted=$true;$initial.element.SetFocus()}
    }
    Start-Sleep -Milliseconds 200
  }
  LauncherPromptStaticEvidence 'before_type' $initial
  if(!$initial -or $initial.count -ne 1 -or !$initial.foreground -or !$initial.focus -or !$initial.root -or !$initial.pattern -or !$initial.empty){throw 'Exact owned prompt keyboard focus not verified before typing'}
  $initial=LauncherPromptEvidence $Handle $expected
  if($initial.count -ne 1 -or !$initial.foreground -or !$initial.focus -or !$initial.root -or !$initial.pattern -or !$initial.empty){throw 'Exact owned prompt keyboard focus changed before typing'}
  LauncherPhase 'owned_overlay_keyboard_focus'
  [System.Windows.Forms.SendKeys]::SendWait($expected)
  $deadline=[DateTime]::UtcNow.AddSeconds(12)
  $last=$null
  do{
    $last=LauncherPromptEvidence $Handle $expected
    if($last.count -eq 1 -and $last.foreground -and $last.focus -and $last.root -and $last.pattern -and $last.exact){
      LauncherPromptStaticEvidence 'after_type' $last
      return
    }
    Start-Sleep -Milliseconds 200
  }while([DateTime]::UtcNow -lt $deadline)
  LauncherPromptStaticEvidence 'after_type_timeout' $last
  throw 'Actual typed launcher prompt not independently read back'
}
function LauncherPhase([string]$Phase){$script:LauncherPhase=$Phase;Write-Host ('LAUNCHER_PHASE '+$Phase)}
$editor=$null;$appProcess=$null
$editState=Join-Path $FixtureRoot 'launcher-editor-state.txt'
try{
  $driverPath='desktop/windows-service-probe/uia-driver.ps1'
  if((git rev-parse "HEAD:$driverPath") -cne 'e61277a266ee77ac74ae6e3e99a0cc24dfde1b65'){throw 'Startup exact native driver identity mismatch'}
  git diff --exit-code -- $driverPath 2>$null|Out-Null
  if($LASTEXITCODE){throw 'Startup exact native driver worktree mismatch'}
  $script:ReadyDriver=(Resolve-Path -LiteralPath $driverPath).Path
  LauncherPhase 'app_start'
  $appProcess=Start-Process -FilePath $App -WorkingDirectory (Split-Path -Parent $App) -PassThru
  $main=FindOwned $appProcess.Id 'Freefall' $true 60
  LauncherPhase 'main_visible'
  WaitLauncherReady $appProcess.Id
  LauncherPhase 'startup_ready_before_close'
  $main=FindOwned $appProcess.Id 'Freefall' $true 10
  $appProcess.Refresh();if($appProcess.HasExited){throw 'Owned shell exited before normal close'}
  if(![FreefallLauncherFixture]::PostMessage($main,0x10,[IntPtr]::Zero,[IntPtr]::Zero)){throw 'Normal owned main-window close was not delivered'}
  LauncherPhase 'normal_close_delivered'
  $null=FindOwned $appProcess.Id 'Freefall' $false 20
  LauncherPhase 'main_hidden'
  $null=FindOwned $appProcess.Id 'Freefall command strip' $false 20
  LauncherPhase 'overlay_hidden'
  $appProcess.Refresh();if($appProcess.HasExited){throw 'Owned shell exited after normal close'}
  OwnedVisibilityEvidence $appProcess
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
  TypeLauncherPromptOnce $overlay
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
    driver_identity='Startup exact native driver identity mismatch'
    driver_worktree='Startup exact native driver worktree mismatch'
    startup_allowlist='Startup receipt action not allowlisted'
    startup_action_receipt='Startup physical action receipt invalid'
    startup_action='Startup physical action not verified'
    startup_sentinel='Startup clipboard sentinel not established'
    startup_report_invalid='Startup report invalid'
    startup_report_ambiguous='Startup report ambiguous'
    startup_report_unsafe='Startup report unsafe readiness'
    startup_report_copy='Startup fresh clipboard report not observed'
    startup_not_ready='Startup registered shortcut and exact unavailable readiness not observed'
    exit_before_close='Owned shell exited before normal close'
    exit_after_close='Owned shell exited after normal close'
    ambiguous_window='Ambiguous owned native window'
    foreground='Exact synthetic fixture foreground could not be verified'
    ax_root='Owned command strip accessibility root missing'
    close_delivery='Normal owned main-window close was not delivered'
    editor_focus='Synthetic independent app did not own focus at shortcut'
    controls='Exact command strip prompt and Start control not independently observed'
    initial_start='Start enabled without entered task'
    overlay_focus='Shortcut strip did not own keyboard focus'
    prompt_initial='Owned launcher prompt not initially empty'
    edit_focus='Exact owned prompt keyboard focus not verified before typing'
    edit_focus_changed='Exact owned prompt keyboard focus changed before typing'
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
  try{OwnedVisibilityEvidence $appProcess}catch{Write-Host 'LAUNCHER_OWNED_VISIBILITY unavailable=true'}
  throw 'Actual owned launcher diagnostic failed'
}finally{
  if($editor -and !$editor.HasExited){Stop-Process -Id $editor.Id -Force;[void]$editor.WaitForExit(10000)}
  if($appProcess -and !$appProcess.HasExited){Stop-Process -Id $appProcess.Id -Force;[void]$appProcess.WaitForExit(10000)}
}
