param(
  [Parameter(Mandatory=$true)][int]$TargetPid,
  [Parameter(Mandatory=$true)][ValidateSet('snapshot','click','model-save-evidence','model-tile-evidence','type','focus-evidence','select','selected','timeout-evidence','core-diagnostic','escape-stop')][string]$Operation,
  [string]$Name='',
  [ValidateSet('','Button','Edit','ComboBox','Text','CheckBox','Hyperlink','ListItem')][string]$Type='',
  [ValidateSet('exact','contains')][string]$Match='exact',
  [string]$Value='',
  [string]$AutomationId='',
  [string]$ExactBounds=''
)
$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:FREEFALL_CI_LOOPBACK_GUARD -ne '1') { throw 'Synthetic Windows CI fixture only' }
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName WindowsBase
Add-Type @'
using System;
using System.Collections.Generic;
using System.Text;
using System.Runtime.InteropServices;
public static class NativeFixtureFocus {
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [StructLayout(LayoutKind.Sequential)] public struct Bounds {public int L,T,R,B;}
 public delegate bool EnumProc(IntPtr h,IntPtr data);
 [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb,IntPtr data);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder text,int n);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Bounds rect); 
 [StructLayout(LayoutKind.Sequential)] public struct Point {public int X,Y;}
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
 [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h,uint flags);
 [DllImport("user32.dll")] static extern bool GetCursorPos(out Point p);
 [DllImport("user32.dll")] static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] static extern void mouse_event(uint flags,uint dx,uint dy,uint data,UIntPtr extra);
 public static bool ClickVisiblePoint(IntPtr h,int x,int y) {
  Bounds r;Point original;var p=new Point{X=x,Y=y};
  if(!IsWindowVisible(h)||IsIconic(h)||GetAncestor(GetForegroundWindow(),2)!=h||!GetWindowRect(h,out r)||x<r.L||x>=r.R||y<r.T||y>=r.B||GetAncestor(WindowFromPoint(p),2)!=h||!GetCursorPos(out original))return false;
  try {if(!SetCursorPos(x,y)||GetAncestor(WindowFromPoint(p),2)!=h||GetAncestor(GetForegroundWindow(),2)!=h)return false;mouse_event(2,0,0,0,UIntPtr.Zero);mouse_event(4,0,0,0,UIntPtr.Zero);return true;}
  finally {SetCursorPos(original.X,original.Y);}
 }
 public static IntPtr[] MainWindows(int pid) {
  var found=new List<IntPtr>(); EnumWindows((h,p)=>{uint id;GetWindowThreadProcessId(h,out id);
   if(id==pid&&IsWindowVisible(h)&&!IsIconic(h)){var t=new StringBuilder(128);GetWindowText(h,t,t.Capacity);Bounds r;
    if((t.ToString()=="Freefall"||t.ToString()=="Freefall Desktop")&&GetWindowRect(h,out r)&&r.R-r.L>=500&&r.B-r.T>=300)found.Add(h);}
   return true;},IntPtr.Zero);return found.ToArray();
 }
}
'@
$window=[Diagnostics.Process]::GetProcessById($TargetPid)
$matches=@([NativeFixtureFocus]::MainWindows($TargetPid))
if ($matches.Count -ne 1) { throw "Expected one visible Freefall main native window, found $($matches.Count) (process $TargetPid)" }
$hwnd=[IntPtr]$matches[0]
if ($hwnd -eq [IntPtr]::Zero -or ![NativeFixtureFocus]::IsWindowVisible($hwnd)) { throw 'Freefall native window is not visible' }
$root=[System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
if (!$root -or $root.Current.ProcessId -ne $TargetPid -or $root.Current.IsOffscreen) {throw 'Native Freefall UIA root is not the visible selected process'}
function Elements {
  $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $list=@()
  foreach ($e in $all) {
    try {
      $b=$e.Current.BoundingRectangle
      if (!$e.Current.IsOffscreen -and $b.Width -gt 0 -and $b.Height -gt 0 -and $e.Current.Name) {
        $toggle=$null;$togglePattern=$null
        if ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern,[ref]$togglePattern)) { $toggle=([System.Windows.Automation.TogglePattern]$togglePattern).Current.ToggleState.ToString() }
        $list+=,[pscustomobject]@{Element=$e;Name=$e.Current.Name;Id=$e.Current.AutomationId;Type=$e.Current.ControlType.ProgrammaticName.Replace('ControlType.','');Enabled=$e.Current.IsEnabled;Toggle=$toggle;Bounds=@([int]$b.X,[int]$b.Y,[int]$b.Width,[int]$b.Height)}
      }
    } catch {}
  }
  return ,$list
}
if ($Operation -eq 'core-diagnostic') {
  $knownJson=@'
{
  "D001": "A required engine runtime component could not be loaded. Check the supported Linux build and package dependencies.",
  "D002": "Cannot create desktop cache.",
  "D003": "Cannot create protected Windows OpenCode workspace.",
  "D004": "Cannot inspect Freefall engine.",
  "D005": "Cannot inspect bundled Node runtime.",
  "D006": "Cannot locate canonical Windows companion resources.",
  "D007": "Cannot locate desktop cache.",
  "D008": "Cannot locate the OpenCode companion.",
  "D009": "Cannot locate verified companion.",
  "D010": "Cannot open Freefall session input.",
  "D011": "Cannot read Freefall session output.",
  "D012": "Cannot verify Freefall engine.",
  "D013": "Could not check Freefall client status.",
  "D014": "Could not check stopping client.",
  "D015": "Could not check the local engine.",
  "D016": "Could not create a private Windows session config.",
  "D017": "Could not create a private brain handshake.",
  "D018": "Could not create a private session config.",
  "D019": "Could not create an owned OpenCode version job.",
  "D020": "Could not create an owned Windows brain job.",
  "D021": "Could not create an owned Windows client job.",
  "D022": "Could not create owned Windows companion job.",
  "D023": "Could not create private companion workspace.",
  "D024": "Could not create protected Windows companion directory.",
  "D025": "Could not create the GUI's private Freefall session.",
  "D026": "Could not create the desktop lifetime job.",
  "D027": "Could not display the OpenCode sharing consent.",
  "D028": "Could not enumerate OpenCode companion file.",
  "D029": "Could not enumerate OpenCode companion.",
  "D030": "Could not generate private directory identity.",
  "D031": "Could not inspect bundled OpenCode companion.",
  "D032": "Could not launch the bundled Windows brain.",
  "D033": "Could not launch the local Freefall brain. Check AppImage permissions and PipeWire.",
  "D034": "Could not launch the verified OpenCode companion.",
  "D035": "Could not launch verified OpenCode service companion.",
  "D036": "Could not locate OpenCode data.",
  "D037": "Could not monitor OpenCode version.",
  "D038": "Could not open installed OpenCode version.",
  "D039": "Could not prepare exact OpenCode service task identity.",
  "D040": "Could not reap Freefall client.",
  "D041": "Could not reserve a local brain address.",
  "D042": "Could not send the consent response.",
  "D043": "Could not start OpenCode companion.",
  "D044": "Could not start OpenCode service companion.",
  "D045": "Could not start the bundled Freefall client.",
  "D046": "Could not verify bundled OpenCode companion.",
  "D047": "Could not write private session config.",
  "D048": "Freefall could not establish the local brain\u2019s identity. No new session should be trusted; stop and retry.",
  "D049": "Freefall ended with an error. See session details.",
  "D050": "Freefall reported a PipeWire capture problem. Check the system\u2019s screen-sharing services and retry in the desktop session.",
  "D051": "Freefall reported a connection failure. Check the local brain and selected provider connection.",
  "D052": "Freefall reported a desktop screen-sharing portal problem. Check the desktop\u2019s XDG portal backend and screen-share permission.",
  "D053": "Freefall reported a timeout. Check provider connectivity and the configured task duration.",
  "D054": "Freefall reported an unavailable display or target window. Open the intended app in the active graphical session and retry.",
  "D055": "Freefall reported denied access. Review application permissions or the provider\u2019s authorization.",
  "D056": "OpenCode companion contains a symbolic link.",
  "D057": "OpenCode companion control channel unavailable.",
  "D058": "OpenCode companion exited before readiness.",
  "D059": "OpenCode companion file permissions are unsafe.",
  "D060": "OpenCode companion identity exceeds the control-message limit.",
  "D061": "OpenCode companion is missing.",
  "D062": "OpenCode companion manifest unavailable.",
  "D063": "OpenCode companion readiness channel unavailable.",
  "D064": "OpenCode companion readiness failed.",
  "D065": "OpenCode companion readiness timed out.",
  "D066": "OpenCode companion readiness was invalid.",
  "D067": "OpenCode companion resolved a different credential, model or recipient. Nothing was started.",
  "D068": "OpenCode companion resource path is not canonical.",
  "D069": "OpenCode companion resource permissions or reparse path are unsafe.",
  "D070": "OpenCode could not create the verified dedicated transient session. No Freefall task started.",
  "D071": "OpenCode dedicated transient session startup timed out.",
  "D072": "OpenCode service companion control unavailable.",
  "D073": "OpenCode service companion exited before readiness.",
  "D074": "OpenCode service companion is not packaged in this build.",
  "D075": "OpenCode service companion readiness unavailable.",
  "D076": "OpenCode service identity exceeds private control limit.",
  "D077": "OpenCode service stopped before task startup.",
  "D078": "OpenCode service task did not receive matching remote sharing consent.",
  "D079": "OpenCode service task stopped before readiness.",
  "D080": "OpenCode transient session readiness failed.",
  "D081": "OpenCode transient session resolved a different model or recipient. Nothing started.",
  "D082": "The OpenCode companion exited before Freefall started.",
  "D083": "The OpenCode companion exited. Freefall is ending this session.",
  "D084": "The Windows terminal could not finish initialization.",
  "D085": "The Windows terminal did not expose a verifiable Freefall disclosure. The session was stopped.",
  "D086": "The local brain did not start within 60 seconds.",
  "D087": "The local brain exited during startup. Check engine dependencies and provider settings.",
  "D088": "The local brain exited unexpectedly.",
  "D089": "The local brain exited unexpectedly. Freefall is ending this session.",
  "D090": "The local brain reported a port collision. Stop the current session and retry.",
  "D091": "The provider reported a credential or authentication problem. Review the selected provider\u2019s connection settings.",
  "D092": "The provider reported a rate limit or quota problem. Check its usage limits before retrying.",
  "D093": "Windows companion resource path is not trusted.",
  "D094": "Windows could not verify lifetime process containment. The engine was not launched.",
  "D095": "Windows refused lifetime process containment. The engine was not launched.",
  "D096": "Windows refused owned OpenCode companion job.",
  "D097": "Windows refused the OpenCode version job.",
  "D098": "Windows refused the owned brain job.",
  "D099": "Windows refused the owned client job.",
  "D100": "Windows temporary folder path is too long for a private OpenCode workspace.",
  "D101": "Windows temporary parent is not trusted."
}
'@
  $known=ConvertFrom-Json $knownJson
  $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $texts=@()
  foreach($e in $all) {
    try {if($e.Current.Name) {$texts+=,$e.Current.Name}} catch {}
  }
  $joined=($texts -join ' ') -replace '\s+',' '
  $codes=@(foreach($entry in $known.PSObject.Properties){if($joined.IndexOf([string]$entry.Value,[StringComparison]::OrdinalIgnoreCase) -ge 0){[string]$entry.Name}})
  $owner=$joined.IndexOf('brain verified: it is the brain this launch started',[StringComparison]::OrdinalIgnoreCase) -ge 0
  $accepted=$joined.IndexOf('consent: accepted for',[StringComparison]::OrdinalIgnoreCase) -ge 0
  $okIds=@([regex]::Matches($joined,'\bc_[0-9]{12}\s+ok=true\b') | ForEach-Object {$_.Value} | Sort-Object -Unique)
  $failedIds=@([regex]::Matches($joined,'\bc_[0-9]{12}\s+ok=false\b') | ForEach-Object {$_.Value} | Sort-Object -Unique)
  [pscustomobject]@{kind='core-diagnostic';codes=$codes;owner=$owner;accepted=$accepted;commandsOk=$okIds.Count;commandsFailed=$failedIds.Count} | ConvertTo-Json -Depth 3 -Compress
  exit 0
}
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
$elements=Elements
if ($Operation -eq 'snapshot') {
  $safe=@($elements | Select-Object Name,Id,Type,Enabled,Toggle,Bounds)
  [pscustomobject]@{window=$root.Current.Name;dpi=[NativeFixtureFocus]::GetDpiForWindow($hwnd);bounds=@([int]$root.Current.BoundingRectangle.X,[int]$root.Current.BoundingRectangle.Y,[int]$root.Current.BoundingRectangle.Width,[int]$root.Current.BoundingRectangle.Height);controls=$safe} | ConvertTo-Json -Depth 5 -Compress
  exit 0
}
if($Operation -eq 'focus-evidence'){
  if($Type -ne 'Edit' -or !$AutomationId -or $Value.Length -gt 512){throw 'Only exact synthetic edit evidence is permitted'}
  $m=@($elements|Where-Object {$_.Enabled -and $_.Type -eq 'Edit' -and $_.Id -ceq $AutomationId -and $_.Name -ceq $Name})
  if($m.Count -ne 1){[pscustomobject]@{found=$false;foreground=$false;focused=$false;valueSupported=$false;valueLength=-1;valueMatches=$false}|ConvertTo-Json -Compress;exit 0}
  $current=$m[0].Element;$focused=[System.Windows.Automation.AutomationElement]::FocusedElement;$walk=[System.Windows.Automation.TreeWalker]::RawViewWalker;$id=($current.GetRuntimeId() -join ',');$same=$false
  for($j=0;$j -lt 32 -and $focused;$j++){if(($focused.GetRuntimeId() -join ',') -ceq $id){$same=$true;break};$focused=$walk.GetParent($focused)}
  $pattern=$null;$supported=$current.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern);$len=-1;$exact=$false
  if($supported){$v=([System.Windows.Automation.ValuePattern]$pattern).Current.Value;$len=$v.Length;$exact=$v -ceq $Value}
  [pscustomobject]@{found=$true;foreground=([NativeFixtureFocus]::GetAncestor([NativeFixtureFocus]::GetForegroundWindow(),2) -eq $hwnd);focused=$same;valueSupported=$supported;valueLength=$len;valueMatches=$exact}|ConvertTo-Json -Compress
  exit 0
}
$controlCandidates=@($elements | Where-Object { $_.Enabled -and (!$Type -or $_.Type -eq $Type) -and (!$AutomationId -or $_.Id -ceq $AutomationId) -and $(if ($Match -eq 'contains') { $_.Name -like "*$Name*" } else { $_.Name -eq $Name }) })
if($ExactBounds){
  $navIds=@{'Diagnostics'='nav-diagnostics';'Models & providers'='nav-models';'Assistant'='nav-assistant';'Verify'='check-integrity';'Copy report'='copy-diagnostics';'OpenAI compatible'='';'Save & select'='save-provider';'Task settings'=''}
  if($Operation -cne 'click' -or $Type -cne 'Button' -or !$navIds.ContainsKey($Name) -or $AutomationId -cne $navIds[$Name] -or $ExactBounds -cnotmatch '^-?\d+,-?\d+,\d+,\d+$'){throw 'Only exact observed owned navigation control bounds are permitted'}
  $rectangles=@($controlCandidates|ForEach-Object {$_.Bounds -join ','}|Sort-Object -Unique)
  if($controlCandidates.Count -lt 1 -or $rectangles.Count -ne 1 -or $rectangles[0] -cne $ExactBounds){throw "Exact owned navigation controls disagreed: count $($controlCandidates.Count), distinct bounds $($rectangles.Count)"}
  if(($Name -cin @('OpenAI compatible','Save & select','Task settings')) -and $controlCandidates.Count -ne 1){throw 'Exact synthetic model control not unique'}
  $bounds=$controlCandidates[0].Bounds
  if($bounds[2] -lt 2 -or $bounds[3] -lt 2){throw 'Exact navigation rectangle is not visible'}
  [void][NativeFixtureFocus]::SetForegroundWindow($hwnd)
  Start-Sleep -Milliseconds 100
  $x=[int][Math]::Floor($bounds[0]+$bounds[2]/2)
  $y=[int][Math]::Floor($bounds[1]+$bounds[3]/2)
  if($AutomationId -ceq 'save-provider'){
    $physicalPoint=[System.Windows.Point]::new(0,0)
    if(!$controlCandidates[0].Element.TryGetClickablePoint([ref]$physicalPoint)){throw 'Exact Save physical clickable point unavailable'}
    $x=[int][Math]::Floor($physicalPoint.X);$y=[int][Math]::Floor($physicalPoint.Y)
    if($x -lt $bounds[0] -or $x -ge ($bounds[0]+$bounds[2]) -or $y -lt $bounds[1] -or $y -ge ($bounds[1]+$bounds[3])){throw 'Exact Save physical clickable point outside observed bounds'}
  }
  $hit=[System.Windows.Automation.AutomationElement]::FromPoint([System.Windows.Point]::new($x,$y))
  $walk=[System.Windows.Automation.TreeWalker]::RawViewWalker
  $candidateIds=@($controlCandidates|ForEach-Object {$_.Element.GetRuntimeId() -join ','})
  $same=$false
  for($i=0;$i -lt 32 -and $hit;$i++){
    if(($hit.GetRuntimeId() -join ',') -cin $candidateIds -and $hit.Current.AutomationId -ceq $AutomationId -and $hit.Current.Name -ceq $Name -and $hit.Current.IsEnabled -and !$hit.Current.IsOffscreen){$same=$true;break}
    $hit=$walk.GetParent($hit)
  }
  if(!$same -or ![NativeFixtureFocus]::ClickVisiblePoint($hwnd,$x,$y)){throw 'Exact owned navigation center hit could not be verified'}
  [pscustomobject]@{ok=$true;operation=$Operation;name=$Name;id=$AutomationId;type=$Type;method='HitTestedNavClick';bounds=$bounds;duplicateCount=$controlCandidates.Count} | ConvertTo-Json -Compress
  exit 0
}
if ($controlCandidates.Count -ne 1) { throw "Expected unique enabled visible $Type control '$Name', found $($controlCandidates.Count)" }
$target=$controlCandidates[0]
$element=$target.Element
$method=$null
$selectedValue=$null;$timeoutDetails=$null
function GetExactTimeout {
  if($Name -cne 'Task timeout' -or $Type -cne 'ComboBox' -or $AutomationId -cne 'timeout' -or $Value -cne '300 seconds'){throw 'Only the synthetic exact timeout choice is permitted'}
  $m=@((Elements)|Where-Object {$_.Enabled -and $_.Name -ceq $Name -and $_.Type -ceq $Type -and $_.Id -ceq $AutomationId})
  if($m.Count -ne 1){return $null};return $m[0].Element
}
function TimeoutLabel([string]$text){
  if($text -ceq ('No time limit ('+[char]0x221e+')')){return 'No time limit'}
  switch -CaseSensitive ($text){
    '30' {'30 seconds';break};'30 seconds' {'30 seconds';break}
    '60' {'60 seconds';break};'60 seconds' {'60 seconds';break}
    '120' {'120 seconds';break};'120 seconds' {'120 seconds';break}
    '300' {'300 seconds';break};'300 seconds' {'300 seconds';break}
    '0' {'No time limit';break}
    default {'unknown'}
  }
}
function TimeoutForeground {
  $fg=[NativeFixtureFocus]::GetForegroundWindow()
  return [NativeFixtureFocus]::GetAncestor($fg,2) -eq $hwnd -or [NativeFixtureFocus]::GetAncestor($fg,3) -eq $hwnd
}
function TimeoutFocus($control){
  if(!$control -or !(TimeoutForeground)){return $false}
  $focused=[System.Windows.Automation.AutomationElement]::FocusedElement;$walk=[System.Windows.Automation.TreeWalker]::RawViewWalker;$rid=($control.GetRuntimeId() -join ',')
  for($j=0;$j -lt 32 -and $focused;$j++){if(($focused.GetRuntimeId() -join ',') -ceq $rid){return $true};$focused=$walk.GetParent($focused)}
  return $false
}
function TimeoutOptions($control){
  if(!$control){return @()}
  $list=@()
  $nodes=$control.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  foreach($n in $nodes){try{
    $label=TimeoutLabel $n.Current.Name
    if($label -eq 'unknown'){continue}
    $sel=$null;$inv=$null
    $canSelect=$n.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern,[ref]$sel)
    $canInvoke=$n.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$inv)
    $list+=,[pscustomobject]@{Element=$n;Label=$label;Type=$n.Current.ControlType.ProgrammaticName.Replace('ControlType.','');Enabled=$n.Current.IsEnabled;Offscreen=$n.Current.IsOffscreen;CanSelect=$canSelect;CanInvoke=$canInvoke}
  }catch{}}
  return $list
}
function TimeoutEvidence {
  $control=GetExactTimeout
  if(!$control){return [pscustomobject]@{found=$false;foreground=$false;focused=$false;expanded='unknown';valueSupported=$false;valueLabel='unknown';selectionSupported=$false;selectionLabel='unknown';selectionCount=0;options=@()}}
  $v=$null;$p=$null;$x=$null;$label='unknown';$selectionLabel='unknown';$count=0;$expanded='unknown'
  $vs=$control.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$v)
  if($vs){$label=TimeoutLabel (([System.Windows.Automation.ValuePattern]$v).Current.Value)}
  $ss=$control.TryGetCurrentPattern([System.Windows.Automation.SelectionPattern]::Pattern,[ref]$p)
  if($ss){$sel=@(([System.Windows.Automation.SelectionPattern]$p).Current.GetSelection());$count=$sel.Count;if($count -eq 1){$selectionLabel=TimeoutLabel $sel[0].Current.Name}}
  if($control.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$x)){$expanded=([System.Windows.Automation.ExpandCollapsePattern]$x).Current.ExpandCollapseState.ToString()}
  $options=@((TimeoutOptions $control)|Select-Object Label,Type,Enabled,Offscreen,CanSelect,CanInvoke)
  return [pscustomobject]@{found=$true;foreground=(TimeoutForeground);focused=(TimeoutFocus $control);expanded=$expanded;valueSupported=$vs;valueLabel=$label;selectionSupported=$ss;selectionLabel=$selectionLabel;selectionCount=$count;options=$options}
}
function VerifyTimeoutChoiceFresh {
  $until=[DateTime]::UtcNow.AddSeconds(3)
  $last=$null
  do{
    $last=TimeoutEvidence
    $known=@(@($last.valueLabel,$last.selectionLabel)|Where-Object {$_ -ne 'unknown'}|Sort-Object -Unique)
    if($last.found -and $last.expanded -eq 'Collapsed' -and $known.Count -eq 1 -and $known[0] -ceq $Value){return [pscustomobject]@{selectedValue=$known[0];evidence=$last}}
    Start-Sleep -Milliseconds 75
  }while([DateTime]::UtcNow -lt $until)
  throw ('Fresh native collapsed timeout evidence mismatch: '+($last|ConvertTo-Json -Depth 4 -Compress))
}
function FocusTimeout {
  $control=GetExactTimeout;if(!$control){throw 'Exact timeout selector unavailable'}
  [void][NativeFixtureFocus]::SetForegroundWindow($hwnd);$control.SetFocus()
  $until=[DateTime]::UtcNow.AddSeconds(2)
  do{$control=GetExactTimeout;if(TimeoutFocus $control){return $control};Start-Sleep -Milliseconds 50}while([DateTime]::UtcNow -lt $until)
  $control=GetExactTimeout;if(!$control){throw 'Exact timeout unavailable for focus recovery'}
  [void][NativeFixtureFocus]::SetForegroundWindow($hwnd);Start-Sleep -Milliseconds 100
  $b=$control.Current.BoundingRectangle;$point=[System.Windows.Point]::new(0,0)
  if(!$control.TryGetClickablePoint([ref]$point)){$point=[System.Windows.Point]::new($b.X+$b.Width/2,$b.Y+$b.Height/2)}
  $x=[int][Math]::Floor($point.X);$y=[int][Math]::Floor($point.Y)
  if($x -lt $b.X -or $x -ge $b.Right -or $y -lt $b.Y -or $y -ge $b.Bottom){throw 'Timeout focus point outside exact native selector'}
  $hit=[System.Windows.Automation.AutomationElement]::FromPoint([System.Windows.Point]::new($x,$y));$walk=[System.Windows.Automation.TreeWalker]::RawViewWalker;$rid=($control.GetRuntimeId() -join ',');$same=$false
  for($j=0;$j -lt 32 -and $hit;$j++){if(($hit.GetRuntimeId() -join ',') -ceq $rid){$same=$true;break};$hit=$walk.GetParent($hit)}
  if(!$same -or ![NativeFixtureFocus]::ClickVisiblePoint($hwnd,$x,$y)){throw 'Exact timeout native focus recovery failed'}
  Start-Sleep -Milliseconds 150;$control=GetExactTimeout
  if(!(TimeoutFocus $control)){throw 'Exact timeout did not acquire native keyboard focus'}
  return $control
}
switch ($Operation) {
  'click' {
    $method=$null
    $pattern=$null
    if ($Type -eq 'Button' -and $element.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$pattern)) {
      $expand=[System.Windows.Automation.ExpandCollapsePattern]$pattern
      if ($expand.Current.ExpandCollapseState -eq [System.Windows.Automation.ExpandCollapseState]::Collapsed) {$expand.Expand();$method='ExpandCollapse.Expand'}
      elseif ($expand.Current.ExpandCollapseState -eq [System.Windows.Automation.ExpandCollapseState]::Expanded) {$expand.Collapse();$method='ExpandCollapse.Collapse'}
    }
    $pattern=$null
    if (!$method -and $Type -ne 'CheckBox' -and $element.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$pattern)) {
      ([System.Windows.Automation.InvokePattern]$pattern).Invoke();$method='Invoke'
    }
    $pattern=$null
    if (!$method -and $Type -ne 'CheckBox' -and $element.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern,[ref]$pattern)) {
      ([System.Windows.Automation.SelectionItemPattern]$pattern).Select();$method='SelectionItem'
    }
    $pattern=$null
    if (!$method -and $element.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern,[ref]$pattern)) {
      ([System.Windows.Automation.TogglePattern]$pattern).Toggle();$method='Toggle'
    }
    if (!$method) {
      if ((!$ExactBounds -and (!$AutomationId -or $target.Id -cne $AutomationId)) -or ($ExactBounds -and ($target.Bounds -join ',') -cne $ExactBounds) -or !$element.Current.IsEnabled -or $element.Current.IsOffscreen) {throw 'No supported native action pattern and no exact visible ID for physical fallback'}
      [void][NativeFixtureFocus]::SetForegroundWindow($hwnd)
      Start-Sleep -Milliseconds 100
      $b=$element.Current.BoundingRectangle
      if ($b.Width -lt 2 -or $b.Height -lt 2 -or $element.Current.IsOffscreen -or !$element.Current.IsEnabled) {throw 'Selected control is no longer visible for physical fallback'}
      $point=[System.Windows.Point]::new(0,0)
      if (!$element.TryGetClickablePoint([ref]$point)) {$point=[System.Windows.Point]::new($b.X+$b.Width/2,$b.Y+$b.Height/2)}
      $x=[int][Math]::Floor($point.X);$y=[int][Math]::Floor($point.Y)
      if ($x -lt $b.X -or $x -ge $b.Right -or $y -lt $b.Y -or $y -ge $b.Bottom) {throw 'Physical fallback point lies outside exact control bounds'}
      $hit=[System.Windows.Automation.AutomationElement]::FromPoint([System.Windows.Point]::new($x,$y))
      $walk=[System.Windows.Automation.TreeWalker]::RawViewWalker
      $id=($element.GetRuntimeId() -join ',');$same=$false
      for($i=0;$i -lt 32 -and $hit;$i++){if(($hit.GetRuntimeId() -join ',') -ceq $id){$same=$true;break};$hit=$walk.GetParent($hit)}
      if (!$same -or ![NativeFixtureFocus]::ClickVisiblePoint($hwnd,$x,$y)) {throw 'Physical fallback did not hit the exact visible control in the same foreground native window'}
      $method='HitTestedClick'
    }
  }
  'type' {
    if($Type -ne 'Edit' -or $Value.Length -gt 512 -or $Value -match '[+^%~{}()\[\]]' -or !$AutomationId -or $target.Id -cne $AutomationId){throw 'Only exact bounded synthetic text typing is permitted'}
    function GetExactEdit {
      $m=@((Elements)|Where-Object {$_.Enabled -and $_.Type -eq 'Edit' -and $_.Id -ceq $AutomationId -and $_.Name -ceq $Name})
      if($m.Count -ne 1){return $null};return $m[0].Element
    }
    function IsExactFocus($current){
      if(!$current -or [NativeFixtureFocus]::GetAncestor([NativeFixtureFocus]::GetForegroundWindow(),2) -ne $hwnd){return $false}
      $focused=[System.Windows.Automation.AutomationElement]::FocusedElement
      $walk=[System.Windows.Automation.TreeWalker]::RawViewWalker;$id=($current.GetRuntimeId() -join ',')
      for($i=0;$i -lt 32 -and $focused;$i++){if(($focused.GetRuntimeId() -join ',') -ceq $id){return $true};$focused=$walk.GetParent($focused)}
      return $false
    }
    [void][NativeFixtureFocus]::SetForegroundWindow($hwnd)
    $element.SetFocus()
    $until=[DateTime]::UtcNow.AddSeconds(2);$current=$null
    while([DateTime]::UtcNow -lt $until){$current=GetExactEdit;if(IsExactFocus $current){break};Start-Sleep -Milliseconds 50}
    if(!(IsExactFocus $current)){
      $current=GetExactEdit;if(!$current){throw 'Exact edit unavailable for focus recovery'}
      [void][NativeFixtureFocus]::SetForegroundWindow($hwnd);Start-Sleep -Milliseconds 100
      $b=$current.Current.BoundingRectangle;$point=[System.Windows.Point]::new(0,0)
      if(!$current.TryGetClickablePoint([ref]$point)){$point=[System.Windows.Point]::new($b.X+$b.Width/2,$b.Y+$b.Height/2)}
      $x=[int][Math]::Floor($point.X);$y=[int][Math]::Floor($point.Y)
      if($x -lt $b.X -or $x -ge $b.Right -or $y -lt $b.Y -or $y -ge $b.Bottom){throw 'Exact edit recovery point is outside its bounds'}
      $hit=[System.Windows.Automation.AutomationElement]::FromPoint([System.Windows.Point]::new($x,$y))
      $walk=[System.Windows.Automation.TreeWalker]::RawViewWalker;$id=($current.GetRuntimeId() -join ',');$same=$false
      for($i=0;$i -lt 32 -and $hit;$i++){if(($hit.GetRuntimeId() -join ',') -ceq $id){$same=$true;break};$hit=$walk.GetParent($hit)}
      if(!$same -or ![NativeFixtureFocus]::ClickVisiblePoint($hwnd,$x,$y)){throw 'Exact edit focus recovery did not hit selected control'}
      Start-Sleep -Milliseconds 100;$current=GetExactEdit
      if(!(IsExactFocus $current)){throw 'Exact native edit did not acquire foreground keyboard focus'}
    }
    [System.Windows.Forms.SendKeys]::SendWait('^a')
    $current=GetExactEdit;if(!(IsExactFocus $current)){throw 'Exact native edit lost focus before typing'}
    [System.Windows.Forms.SendKeys]::SendWait($Value)
    $until=[DateTime]::UtcNow.AddSeconds(3);$observedLength=-1;$verified=$false
    while([DateTime]::UtcNow -lt $until){
      $current=GetExactEdit;if(!$current){Start-Sleep -Milliseconds 50;continue}
      $pattern=$null
      if($current.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern)){
        $valueRead=([System.Windows.Automation.ValuePattern]$pattern).Current.Value;$observedLength=$valueRead.Length
        if($valueRead -ceq $Value -and (IsExactFocus $current)){$verified=$true;break}
      }
      Start-Sleep -Milliseconds 50
    }
    if(!$verified){throw "Fresh exact native edit readback mismatch (expected length $($Value.Length), observed length $observedLength)"}
    $method='FocusedSendWaitFreshValue'
  }
  'select' {
    $control=FocusTimeout
    $before=TimeoutEvidence
    $known=@(@($before.valueLabel,$before.selectionLabel)|Where-Object {$_ -ne 'unknown'}|Sort-Object -Unique)
    if($before.expanded -eq 'Collapsed' -and $known.Count -eq 1 -and $known[0] -ceq $Value){$method='AlreadyExactNativeSelection'}
    else{
      $expandPattern=$null
      if(!$control.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$expandPattern)){throw 'Native timeout selector has no ExpandCollapsePattern'}
      $expand=[System.Windows.Automation.ExpandCollapsePattern]$expandPattern
      if($expand.Current.ExpandCollapseState -eq [System.Windows.Automation.ExpandCollapseState]::Collapsed){$expand.Expand()}
      $until=[DateTime]::UtcNow.AddSeconds(2);$options=@()
      do{$control=GetExactTimeout;$options=@(TimeoutOptions $control);if($control -and @($options|Where-Object {$_.Label -ceq $Value -and $_.Enabled}).Count -gt 0){break};Start-Sleep -Milliseconds 75}while([DateTime]::UtcNow -lt $until)
      if(!(TimeoutForeground)){throw 'Timeout selector lost same-window foreground after expansion'}
      $semantic=@($options|Where-Object {$_.Label -ceq $Value -and $_.Enabled -and $_.CanSelect})
      if($semantic.Count -eq 1){$pattern=$null;if(!$semantic[0].Element.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern,[ref]$pattern)){throw 'Exact current timeout selection item pattern unavailable'};([System.Windows.Automation.SelectionItemPattern]$pattern).Select();$method='ExactNativeSelectionItem'}
      elseif($semantic.Count -gt 1){throw 'Ambiguous exact native timeout selection items'}
      else{
        $invoke=@($options|Where-Object {$_.Label -ceq $Value -and $_.Enabled -and $_.CanInvoke})
        if($invoke.Count -eq 1){$pattern=$null;if(!$invoke[0].Element.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern,[ref]$pattern)){throw 'Exact current timeout invoke pattern unavailable'};([System.Windows.Automation.InvokePattern]$pattern).Invoke();$method='ExactNativeOptionInvoke'}
        elseif($invoke.Count -gt 1){throw 'Ambiguous exact native timeout invoke items'}
        else{
          $ordered=@($options|Where-Object {$_.Enabled -and $_.Type -in @('ListItem','MenuItem','DataItem')}|ForEach-Object {$_.Label})
          $expected=@('30 seconds','60 seconds','120 seconds','300 seconds','No time limit')
          if($ordered.Count -ne $expected.Count -or (Compare-Object ($ordered|Sort-Object) ($expected|Sort-Object))){throw ('Exact native timeout options unavailable: '+((TimeoutEvidence)|ConvertTo-Json -Depth 4 -Compress))}
          $index=[Array]::IndexOf($ordered,$Value);if($index -lt 0){throw 'Exact native timeout option absent'}
          if(!(TimeoutFocus (GetExactTimeout))){throw 'Native timeout keyboard selection focus not exact'}
          [System.Windows.Forms.SendKeys]::SendWait('{HOME}')
          for($j=0;$j -lt $index;$j++){Start-Sleep -Milliseconds 75;if(!(TimeoutFocus (GetExactTimeout))){throw 'Timeout focus changed before native option navigation'};[System.Windows.Forms.SendKeys]::SendWait('{DOWN}')}
          if(!(TimeoutFocus (GetExactTimeout))){throw 'Timeout focus changed before native option acceptance'}
          [System.Windows.Forms.SendKeys]::SendWait('{ENTER}');$method='FocusCheckedObservedOptionOrder'
        }
      }
      Start-Sleep -Milliseconds 100
      $current=GetExactTimeout;$xp=$null
      if($current -and $current.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$xp) -and ([System.Windows.Automation.ExpandCollapsePattern]$xp).Current.ExpandCollapseState -eq [System.Windows.Automation.ExpandCollapseState]::Expanded){
        $e=TimeoutEvidence;$actual=@(@($e.valueLabel,$e.selectionLabel)|Where-Object {$_ -ne 'unknown'}|Sort-Object -Unique)
        if($actual.Count -ne 1 -or $actual[0] -cne $Value){throw ('Native timeout remained expanded without exact selected value: '+($e|ConvertTo-Json -Depth 4 -Compress))}
        ([System.Windows.Automation.ExpandCollapsePattern]$xp).Collapse()
      }
    }
    $verified=VerifyTimeoutChoiceFresh;$selectedValue=$verified.selectedValue;$timeoutDetails=$verified.evidence
  }
  'selected' {$verified=VerifyTimeoutChoiceFresh;$selectedValue=$verified.selectedValue;$timeoutDetails=$verified.evidence;$method='FreshNativeActualSelection'}
  'timeout-evidence' {TimeoutEvidence|ConvertTo-Json -Depth 4 -Compress;exit 0}
  'escape-stop' {
    if($Name -cne 'Stop' -or $Type -cne 'Button' -or $AutomationId -cne 'stop-task'){throw 'Only exact synthetic composer Stop Escape is permitted'}
    [void][NativeFixtureFocus]::SetForegroundWindow($hwnd)
    $element.SetFocus()
    if([NativeFixtureFocus]::GetAncestor([NativeFixtureFocus]::GetForegroundWindow(),2) -ne $hwnd){throw 'Synthetic Freefall focus was not established'}
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    Start-Sleep -Milliseconds 120
    if([NativeFixtureFocus]::GetAncestor([NativeFixtureFocus]::GetForegroundWindow(),2) -ne $hwnd){throw 'Synthetic Freefall focus changed before second Escape'}
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    $method='native-escape-twice'
  }
}
[pscustomobject]@{ok=$true;operation=$Operation;name=$target.Name;id=$target.Id;type=$target.Type;method=$method;selectedValue=$selectedValue;timeoutDetails=$timeoutDetails;bounds=$target.Bounds} | ConvertTo-Json -Compress
