param(
  [Parameter(Mandatory=$true)][int]$TargetPid,
  [Parameter(Mandatory=$true)][ValidateSet('snapshot','click','type','select','selected')][string]$Operation,
  [string]$Name='',
  [ValidateSet('','Button','Edit','ComboBox','Text','CheckBox','Hyperlink','ListItem')][string]$Type='',
  [ValidateSet('exact','contains')][string]$Match='exact',
  [string]$Value='',
  [string]$AutomationId=''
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
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
 [StructLayout(LayoutKind.Sequential)] public struct Bounds {public int L,T,R,B;}
 public delegate bool EnumProc(IntPtr h,IntPtr data);
 [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb,IntPtr data);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint id);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h,StringBuilder text,int n);
 [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h,out Bounds rect); 
 [StructLayout(LayoutKind.Sequential)] public struct Point {public int X,Y;}
 [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point p);
 [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h,uint flags);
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
$elements=Elements
if ($Operation -eq 'snapshot') {
  $safe=@($elements | Select-Object Name,Id,Type,Enabled,Toggle,Bounds)
  [pscustomobject]@{window=$root.Current.Name;bounds=@([int]$root.Current.BoundingRectangle.X,[int]$root.Current.BoundingRectangle.Y,[int]$root.Current.BoundingRectangle.Width,[int]$root.Current.BoundingRectangle.Height);controls=$safe} | ConvertTo-Json -Depth 5 -Compress
  exit 0
}
$matches=@($elements | Where-Object { $_.Enabled -and (!$Type -or $_.Type -eq $Type) -and (!$AutomationId -or $_.Id -ceq $AutomationId) -and $(if ($Match -eq 'contains') { $_.Name -like "*$Name*" } else { $_.Name -eq $Name }) })
if ($matches.Count -ne 1) { throw "Expected unique enabled visible $Type control '$Name', found $($matches.Count)" }
$target=$matches[0]
$element=$target.Element
$method=$null
$selectedValue=$null
function VerifyTimeoutChoice {
  if ($Name -cne 'Task timeout' -or $Type -cne 'ComboBox' -or $AutomationId -cne 'timeout' -or $Value -cne '300 seconds') {throw 'Only the synthetic test timeout choice is permitted'}
  $current=@((Elements) | Where-Object {$_.Enabled -and $_.Name -ceq $Name -and $_.Type -ceq $Type -and $_.Id -ceq $AutomationId})
  if ($current.Count -ne 1) {throw 'Native timeout selector changed or is not uniquely visible'}
  $control=$current[0].Element
  $valuePattern=$null
  if ($control.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$valuePattern)) {
    $actual=([System.Windows.Automation.ValuePattern]$valuePattern).Current.Value
    if ($actual -ceq $Value -or $actual -ceq '300') {return $Value}
  }
  $selectionPattern=$null
  if ($control.TryGetCurrentPattern([System.Windows.Automation.SelectionPattern]::Pattern,[ref]$selectionPattern)) {
    $items=@(([System.Windows.Automation.SelectionPattern]$selectionPattern).Current.GetSelection())
    if ($items.Count -eq 1 -and $items[0].Current.Name -ceq $Value) {return $Value}
  }
  throw 'Native collapsed timeout selected value could not be verified'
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
      if (!$AutomationId -or $target.Id -cne $AutomationId -or !$element.Current.IsEnabled -or $element.Current.IsOffscreen) {throw 'No supported native action pattern and no exact visible ID for physical fallback'}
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
    if ($Type -ne 'Edit' -or $Value.Length -gt 512 -or $Value -match '[+^%~{}()\[\]]') { throw 'Only bounded synthetic text typing is permitted' }
    [void][NativeFixtureFocus]::SetForegroundWindow($hwnd)
    $element.SetFocus()
    Start-Sleep -Milliseconds 100
    [System.Windows.Forms.SendKeys]::SendWait('^a')
    [System.Windows.Forms.SendKeys]::SendWait($Value)
    Start-Sleep -Milliseconds 100
    $pattern=$null
    if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$pattern)) {
      if (([System.Windows.Automation.ValuePattern]$pattern).Current.Value -ne $Value) { throw 'Input value did not match synthetic typed text' }
    }
  }
  'select' {
    if ($Name -cne 'Task timeout' -or $Type -cne 'ComboBox' -or $AutomationId -cne 'timeout' -or $Value -cne '300 seconds') { throw 'Only the synthetic test timeout choice is permitted' }
    [void][NativeFixtureFocus]::SetForegroundWindow($hwnd)
    $element.SetFocus()
    $pattern=$null
    if ($element.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$pattern)) { ([System.Windows.Automation.ExpandCollapsePattern]$pattern).Expand() }
    Start-Sleep -Milliseconds 150
    [System.Windows.Forms.SendKeys]::SendWait('{HOME}{DOWN}{DOWN}{DOWN}{ENTER}')
    Start-Sleep -Milliseconds 150
    $selectedValue=VerifyTimeoutChoice
  }
  'selected' {$selectedValue=VerifyTimeoutChoice}
}
[pscustomobject]@{ok=$true;operation=$Operation;name=$target.Name;id=$target.Id;type=$target.Type;method=$method;selectedValue=$selectedValue;bounds=$target.Bounds} | ConvertTo-Json -Compress
