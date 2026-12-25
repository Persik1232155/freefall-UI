param([Parameter(Mandatory=$true)][long]$WindowHandle,[Parameter(Mandatory=$true)][string]$StatusPath)
$ErrorActionPreference='Stop'
if ($env:FREEFALL_HOST_PROBE -ne '1') { throw 'Synthetic Windows CI fixture only' }
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
$root=[System.Windows.Automation.AutomationElement]::FromHandle([IntPtr]$WindowHandle)
if (!$root -or $root.Current.Name -ne 'FreefallSyntheticWebViewProbe') { throw 'Synthetic native probe window not found' }
function Find-Control([string]$Name,[System.Windows.Automation.ControlType]$Type) {
  $conditions = [System.Windows.Automation.Condition[]]@(
    ([System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,$Name)),
    ([System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::ControlTypeProperty,$Type)),
    ([System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::IsOffscreenProperty,$false))
  )
  $condition = [System.Windows.Automation.AndCondition]::new($conditions)
  $until=(Get-Date).AddSeconds(30)
  do {
    $items=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)
    if ($items.Count -eq 1) {
      $element=$items[0]
      $rect=$element.Current.BoundingRectangle
      if ($element.Current.IsEnabled -and $rect.Width -gt 1 -and $rect.Height -gt 1) { return $element }
    }
    Start-Sleep -Milliseconds 250
  } while ((Get-Date) -lt $until)
  throw "Unique visible native control unavailable: $Name"
}
$button=Find-Control 'Synthetic host action' ([System.Windows.Automation.ControlType]::Button)
$invoke=[System.Windows.Automation.InvokePattern]$button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
$invoke.Invoke()
$input=Find-Control 'Synthetic text input' ([System.Windows.Automation.ControlType]::Edit)
$input.SetFocus()
[System.Windows.Forms.SendKeys]::SendWait('FREEFALL HOST EDITOR')
$until=(Get-Date).AddSeconds(20)
do {
  if (Test-Path -LiteralPath ($StatusPath+'.action')) {
    try {
      $state=Get-Content -LiteralPath ($StatusPath+'.action') -Raw | ConvertFrom-Json
      if ($state.clicked -eq $true -and $state.typed -eq 'FREEFALL HOST EDITOR') {
        Write-Host 'PASS actual UIA Invoke and keyboard typing; independent native WebView2 marker verified'
        exit 0
      }
    } catch {}
  }
  Start-Sleep -Milliseconds 200
} while ((Get-Date) -lt $until)
throw 'Independent native click/type marker did not reach expected state'
