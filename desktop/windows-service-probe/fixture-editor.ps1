param([Parameter(Mandatory=$true)][string]$OutputPath)
$ErrorActionPreference='Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:FREEFALL_CI_LOOPBACK_GUARD -ne '1') { throw 'Synthetic CI editor only' }
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$form = New-Object System.Windows.Forms.Form
$form.Text = 'FreefallFixtureEditor'
$form.ClientSize = [System.Drawing.Size]::new(760,440)
$form.StartPosition = 'CenterScreen'
$form.FormBorderStyle = 'FixedSingle'
$form.MaximizeBox = $false
$form.BackColor = [System.Drawing.Color]::FromArgb(220,0,180)
$label = New-Object System.Windows.Forms.Label
$label.Text='Synthetic test editor. Type the requested phrase into the field below.'
$label.Font = [System.Drawing.Font]::new('Segoe UI',14)
$label.ForeColor = [System.Drawing.Color]::White
$label.Location = [System.Drawing.Point]::new(32,25)
$label.Size = [System.Drawing.Size]::new(685,55)
$field = New-Object System.Windows.Forms.TextBox
$field.Multiline = $true
$field.Font = [System.Drawing.Font]::new('Segoe UI',22)
$field.BackColor = [System.Drawing.Color]::FromArgb(180,245,210)
$field.ForeColor = [System.Drawing.Color]::Black
$field.Location = [System.Drawing.Point]::new(45,105)
$field.Size = [System.Drawing.Size]::new(670,270)
$field.Add_TextChanged({ [System.IO.File]::WriteAllText($OutputPath,$field.Text) })
$form.Controls.Add($label)
$form.Controls.Add($field)
$form.Add_Shown({ $form.Activate(); $field.Focus() })
[System.IO.File]::WriteAllText($OutputPath,'')
[System.Windows.Forms.Application]::Run($form)
