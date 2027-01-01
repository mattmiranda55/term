# Installs Term, uses it, takes pictures of the screen and uninstalls it. Only for a test machine.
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
New-Item build\pictures -ItemType Directory -Force | Out-Null
function Picture($name) {
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
    $picture.Save("$PWD\build\pictures\$name.png")
}
function Press($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep 2 }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Windows {
    $is_term = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ProcessIdProperty), $term.Id
    [System.Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $is_term).Count
}
function Shells { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($term.Id)" | Where-Object Name -eq "cmd.exe").Count }
Picture "1-open"
Get-Content build\term-errors.txt
$term.Refresh()
Check "Term still runs" (-not $term.HasExited)
Check "it has a window" ($term.MainWindowHandle -ne 0)
Check "it started a shell" ((Shells) -eq 1)

(New-Object -ComObject WScript.Shell).AppActivate($term.Id) | Out-Null
Start-Sleep 1
Press 'echo typed> "{%}TEMP{%}\typed.txt"{ENTER}'
Press 'dir \{ENTER}'
Picture "2-typed"
Check "a typed command runs" ((Get-Content "$env:TEMP\typed.txt" -ErrorAction SilentlyContinue) -eq "typed")
Add-Content "$env:USERPROFILE\.bash_history" 'echo recalled> "%TEMP%\recalled.txt"'
Press '^+h'
Press 'recalled'
Picture "3-past-commands"
# The first Return types the command, and the second runs it.
Press '{ENTER}'
Check "a past command waits for Return" (-not (Test-Path "$env:TEMP\recalled.txt"))
Press '{ENTER}'
Check "a past command runs" ((Get-Content "$env:TEMP\recalled.txt" -ErrorAction SilentlyContinue) -eq "recalled")
Press '^+d'
Picture "4-split"
Check "a split starts a shell" ((Shells) -eq 2)
Press '^`'
# The first time takes a while without a graphics card.
Start-Sleep 4
Picture "5-overlay"
Check "the overlay starts a shell" ((Shells) -eq 3)
Press '^`'
$before = Windows
Press '^+,'
Start-Sleep 2
Picture "6-settings"
Check "the settings open" ((Windows) -eq $before + 1)
$term.Refresh()
Check "Term still runs after that" (-not $term.HasExited)

# The installer runs over the open app, as an update would.
$setup = Start-Process build\Term-Setup.exe $quiet -Wait -PassThru
Check "it installs again over an open Term" ($setup.ExitCode -eq 0)
Get-Process Term -ErrorAction SilentlyContinue | Stop-Process -Force

# A new user does not always have this key yet.
if (-not (Test-Path $run)) { New-Item $run | Out-Null }
New-ItemProperty $run -Name Term -Value $app -Force | Out-Null
Start-Process "$env:LOCALAPPDATA\Programs\Term\unins000.exe" $quiet -Wait
# The uninstaller goes on for a moment as a copy of itself.
for ($i = 0; $i -lt 20 -and ((Test-Path $app) -or (Entry)); $i++) { Start-Sleep 1 }
Check "the app is gone" (-not (Test-Path $app))
Check "the Start menu is clean" (-not (Test-Path $link))
Check "Installed apps is clean" (-not (Entry))
Check "it no longer starts at login" (-not (Get-ItemProperty $run).Term)
