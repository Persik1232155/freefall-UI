param(
  [Parameter(Mandatory=$true)][int]$TargetPid,
  [Parameter(Mandatory=$true)][ValidateSet('snapshot','click','type','select')][string]$Operation,
  [string]$Name='',
  [ValidateSet('','Button','Edit','ComboBox','Text','CheckBox','Hyperlink','ListItem')][string]$Type='',
  [ValidateSet('exact','contains')][string]$Match='exact',
  [string]$Value=''
)
$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:FREEFALL_CI_LOOPBACK_GUARD -ne '1') { throw 'Synthetic Windows CI fixture only' }
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class NativeFixtureFocus {
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
}
'@
$window=[Diagnostics.Process]::GetProcessById($TargetPid)
$roots=[System.Windows.Automation.AutomationElement]::RootElement.FindAll(
  [System.Windows.Automation.TreeScope]::Children,
  [System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ProcessIdProperty,$TargetPid)
)
$visible=@()
foreach ($item in $roots) {
  try {
    $bounds=$item.Current.BoundingRectangle
    if (!$item.Current.IsOffscreen -and $bounds.Width -ge 500 -and $bounds.Height -ge 300 -and $item.Current.Name -match '^Freefall(?: Desktop)?) { $visible+=,$item }
  } catch {}
}
if ($visible.Count -ne 1) { throw "Expected one visible Freefall Desktop window, found $($visible.Count) (process $TargetPid)" }
$root=$visible[0]
$hwnd=[IntPtr]$root.Current.NativeWindowHandle
if ($hwnd -eq [IntPtr]::Zero -or ![NativeFixtureFocus]::IsWindowVisible($hwnd)) { throw 'Freefall native window is not visible' }
function Elements {
  $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $list=@()
  foreach ($e in $all) {
    try {
      $b=$e.Current.BoundingRectangle
      if (!$e.Current.IsOffscreen -and $b.Width -gt 0 -and $b.Height -gt 0 -and $e.Current.Name) {
        $toggle=$null;$togglePattern=$null
        if ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern,[ref]$togglePattern)) { $toggle=([System.Windows.Automation.TogglePattern]$togglePattern).Current.ToggleState.ToString() }
        $list+=,[pscustomobject]@{Element=$e;Name=$e.Current.Name;Type=$e.Current.ControlType.ProgrammaticName.Replace('ControlType.','');Enabled=$e.Current.IsEnabled;Toggle=$toggle;Bounds=@([int]$b.X,[int]$b.Y,[int]$b.Width,[int]$b.Height)}
      }
    } catch {}
  }
  return ,$list
}
$elements=Elements
if ($Operation -eq 'snapshot') {
  $safe=@($elements | Select-Object Name,Type,Enabled,Toggle,Bounds)
  [pscustomobject]@{window=$root.Current.Name;bounds=@([int]$root.Current.BoundingRectangle.X,[int]$root.Current.BoundingRectangle.Y,[int]$root.Current.BoundingRectangle.Width,[int]$root.Current.BoundingRectangle.Height);controls=$safe} | ConvertTo-Json -Depth 5 -Compress
  exit 0
}
$matches=@($elements | Where-Object { $_.Enabled -and (!$Type -or $_.Type -eq $Type) -and $(if ($Match -eq 'contains') { $_.Name -like "*$Name*" } else { $_.Name -eq $Name }) })
if ($matches.Count -ne 1) { throw "Expected unique enabled visible $Type control '$Name', found $($matches.Count)" }
$target=$matches[0]
$element=$target.Element
switch ($Operation) {
  'click' {
    if ($Type -eq 'CheckBox') {
      $pattern=$element.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
      ([System.Windows.Automation.TogglePattern]$pattern).Toggle()
    } else {
      $pattern=$element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
      ([System.Windows.Automation.InvokePattern]$pattern).Invoke()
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
    if ($Name -ne 'Task timeout' -or $Type -ne 'ComboBox' -or $Value -ne '300 seconds') { throw 'Only the synthetic test timeout choice is permitted' }
    [void][NativeFixtureFocus]::SetForegroundWindow($hwnd)
    $element.SetFocus()
    $pattern=$null
    if ($element.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$pattern)) { ([System.Windows.Automation.ExpandCollapsePattern]$pattern).Expand() }
    Start-Sleep -Milliseconds 150
    [System.Windows.Forms.SendKeys]::SendWait('{HOME}{DOWN}{DOWN}{DOWN}{ENTER}')
    Start-Sleep -Milliseconds 150
    $selection=@((Elements) | Where-Object { $_.Name -eq $Value -and ($_.Type -eq 'Text' -or $_.Type -eq 'ListItem') })
    $valuePattern=$null
    $verified=$false
    if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$valuePattern)) { $verified=(([System.Windows.Automation.ValuePattern]$valuePattern).Current.Value -eq $Value) }
    if (!$verified -and $selection.Count -eq 0) { throw 'Native timeout choice could not be verified' }
  }
}
[pscustomobject]@{ok=$true;operation=$Operation;name=$target.Name;type=$target.Type;bounds=$target.Bounds} | ConvertTo-Json -Compress
) { $visible+=,$item }
  } catch {}
}
if ($visible.Count -ne 1) { throw "Expected one visible Freefall Desktop window, found $($visible.Count) (process $TargetPid)" }
$root=$visible[0]
$hwnd=[IntPtr]$root.Current.NativeWindowHandle
if ($hwnd -eq [IntPtr]::Zero -or ![NativeFixtureFocus]::IsWindowVisible($hwnd)) { throw 'Freefall native window is not visible' }
function Elements {
  $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $list=@()
  foreach ($e in $all) {
    try {
      $b=$e.Current.BoundingRectangle
      if (!$e.Current.IsOffscreen -and $b.Width -gt 0 -and $b.Height -gt 0 -and $e.Current.Name) {
        $toggle=$null;$togglePattern=$null
        if ($e.TryGetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern,[ref]$togglePattern)) { $toggle=([System.Windows.Automation.TogglePattern]$togglePattern).Current.ToggleState.ToString() }
        $list+=,[pscustomobject]@{Element=$e;Name=$e.Current.Name;Type=$e.Current.ControlType.ProgrammaticName.Replace('ControlType.','');Enabled=$e.Current.IsEnabled;Toggle=$toggle;Bounds=@([int]$b.X,[int]$b.Y,[int]$b.Width,[int]$b.Height)}
      }
    } catch {}
  }
  return ,$list
}
$elements=Elements
if ($Operation -eq 'snapshot') {
  $safe=@($elements | Select-Object Name,Type,Enabled,Toggle,Bounds)
  [pscustomobject]@{window=$root.Current.Name;bounds=@([int]$root.Current.BoundingRectangle.X,[int]$root.Current.BoundingRectangle.Y,[int]$root.Current.BoundingRectangle.Width,[int]$root.Current.BoundingRectangle.Height);controls=$safe} | ConvertTo-Json -Depth 5 -Compress
  exit 0
}
$matches=@($elements | Where-Object { $_.Enabled -and (!$Type -or $_.Type -eq $Type) -and $(if ($Match -eq 'contains') { $_.Name -like "*$Name*" } else { $_.Name -eq $Name }) })
if ($matches.Count -ne 1) { throw "Expected unique enabled visible $Type control '$Name', found $($matches.Count)" }
$target=$matches[0]
$element=$target.Element
switch ($Operation) {
  'click' {
    if ($Type -eq 'CheckBox') {
      $pattern=$element.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
      ([System.Windows.Automation.TogglePattern]$pattern).Toggle()
    } else {
      $pattern=$element.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
      ([System.Windows.Automation.InvokePattern]$pattern).Invoke()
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
    if ($Name -ne 'Task timeout' -or $Type -ne 'ComboBox' -or $Value -ne '300 seconds') { throw 'Only the synthetic test timeout choice is permitted' }
    [void][NativeFixtureFocus]::SetForegroundWindow($hwnd)
    $element.SetFocus()
    $pattern=$null
    if ($element.TryGetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern,[ref]$pattern)) { ([System.Windows.Automation.ExpandCollapsePattern]$pattern).Expand() }
    Start-Sleep -Milliseconds 150
    [System.Windows.Forms.SendKeys]::SendWait('{HOME}{DOWN}{DOWN}{DOWN}{ENTER}')
    Start-Sleep -Milliseconds 150
    $selection=@((Elements) | Where-Object { $_.Name -eq $Value -and ($_.Type -eq 'Text' -or $_.Type -eq 'ListItem') })
    $valuePattern=$null
    $verified=$false
    if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$valuePattern)) { $verified=(([System.Windows.Automation.ValuePattern]$valuePattern).Current.Value -eq $Value) }
    if (!$verified -and $selection.Count -eq 0) { throw 'Native timeout choice could not be verified' }
  }
}
[pscustomobject]@{ok=$true;operation=$Operation;name=$target.Name;type=$target.Type;bounds=$target.Bounds} | ConvertTo-Json -Compress
