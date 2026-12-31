# Installs Term, opens it, takes a picture of the screen and uninstalls it. Only for a test machine.
$ErrorActionPreference = "Stop"
$app = "$env:LOCALAPPDATA\Programs\Term\Term.exe"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Term.lnk"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
function Entry { Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" | Where-Object DisplayName -like "Term*" }
function Check($what, $is) { if ($is) { "ok: $what" } else { throw "failed: $what" } }

$quiet = "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"
$setup = Start-Process build\Term-Setup.exe $quiet -Wait -PassThru
Check "the installer finishes" ($setup.ExitCode -eq 0)
Check "the app is there" (Test-Path $app)
Check "it is in the Start menu" (Test-Path $link)
Check "it is under Installed apps" ((Entry).DisplayVersion)

$term = Start-Process $app -PassThru -RedirectStandardError build\term-errors.txt
Start-Sleep 10
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
[System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
$picture.Save("$PWD\build\term-windows.png")
Get-Content build\term-errors.txt
$term.Refresh()
Check "Term still runs" (-not $term.HasExited)
Check "it has a window" ($term.MainWindowHandle -ne 0)
Check "it started a shell" (Get-CimInstance Win32_Process -Filter "ParentProcessId=$($term.Id)" | Where-Object Name -eq "cmd.exe")

# The installer runs over the open app, as an update would.
$setup = Start-Process build\Term-Setup.exe $quiet -Wait -PassThru
Check "it installs again over an open Term" ($setup.ExitCode -eq 0)
Get-Process Term -ErrorAction SilentlyContinue | Stop-Process -Force

New-ItemProperty $run -Name Term -Value $app -Force | Out-Null
Start-Process "$env:LOCALAPPDATA\Programs\Term\unins000.exe" $quiet -Wait
# The uninstaller goes on for a moment as a copy of itself.
for ($i = 0; $i -lt 20 -and ((Test-Path $app) -or (Entry)); $i++) { Start-Sleep 1 }
Check "the app is gone" (-not (Test-Path $app))
Check "the Start menu is clean" (-not (Test-Path $link))
Check "Installed apps is clean" (-not (Entry))
Check "it no longer starts at login" (-not (Get-ItemProperty $run).Term)
