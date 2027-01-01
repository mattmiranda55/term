# Installs Term, uses it, takes pictures of the screen and uninstalls it. Only for a test machine.
$ErrorActionPreference = "Stop"
$app = "$env:LOCALAPPDATA\Programs\Term\Term.exe"
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Term.lnk"
$desktop = "$([Environment]::GetFolderPath("Desktop"))\Term.lnk"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
function Entry { Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*" | Where-Object DisplayName -like "Term*" }
function Check($what, $is) { if ($is) { "ok: $what" } else { throw "failed: $what" } }

$quiet = "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"
$setup = Start-Process build\Term-Setup.exe $quiet -Wait -PassThru
Check "the installer finishes" ($setup.ExitCode -eq 0)
Check "the app is there" (Test-Path $app)
Check "it is in the Start menu" (Test-Path $link)
Check "it is under Installed apps" ((Entry).DisplayVersion)
function Starts-At-Login { (Get-ItemProperty $run -ErrorAction SilentlyContinue).Term -eq "`"$app`"" }
Check "it adds no desktop shortcut or start at login by itself" (-not (Test-Path $desktop) -and -not (Starts-At-Login))

New-Item -ItemType Directory -Force "$env:APPDATA\com.mattmiranda55.term" | Out-Null
Set-Content "$env:APPDATA\com.mattmiranda55.term\prefs.json" '{"alertsForCommands": true}'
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
Add-Type -Namespace Native -Name Input -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, uint data, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte code, uint what, System.UIntPtr extra);
'@
# Holds Ctrl and clicks near the left edge of the window, halfway down.
function Click-Link {
    $term.Refresh()
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($term.MainWindowHandle).Current.BoundingRectangle
    $at = [int]($window.X + 30), [int]($window.Y + $window.Height / 2)
    $none = [UIntPtr]::Zero
    [Native.Input]::SetCursorPos($at[0], $at[1]) | Out-Null
    Start-Sleep 1
    [Native.Input]::keybd_event(0x11, 0, 0, $none)
    Start-Sleep 1
    [Native.Input]::mouse_event(2, 0, 0, 0, $none)
    [Native.Input]::mouse_event(4, 0, 0, 0, $none)
    Start-Sleep 1
    [Native.Input]::keybd_event(0x11, 0, 2, $none)
    Start-Sleep 2
}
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
Press 'cd /d C:\Windows{ENTER}'
Press '^+t'
Press 'cd> "{%}TEMP{%}\folder.txt"{ENTER}'
Check "a new tab starts in the same folder" ((Get-Content "$env:TEMP\folder.txt" -ErrorAction SilentlyContinue) -eq "C:\Windows")
Press 'for /l {%}i in {(}1,1,60{)} do @echo win.ini{ENTER}'
Click-Link
Picture "4-link"
$editor = Get-CimInstance Win32_Process | Where-Object { $_.ParentProcessId -eq $term.Id -and $_.CommandLine -like "*win.ini*" }
Check "a click opens a file in an editor" ($editor.Count -eq 1 -or $editor.ProcessId)
$editor | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
(New-Object -ComObject WScript.Shell).AppActivate($term.Id) | Out-Null
Start-Sleep 1
Press 'ping -n 60 127.0.0.1{ENTER}'
Press '^+w'
Picture "5-question"
Press '{ESC}'
Check "closing asks while a program runs" ((Shells) -eq 2)
Press '^c'
Press '^+w'
Check "closing does not ask at the prompt" ((Shells) -eq 1)
# It goes on in the background during the next steps.
Press 'ping -n 33 127.0.0.1{ENTER}'
Press '^+t'
Press '^+d'
Picture "6-split"
Check "a split starts a shell" ((Shells) -eq 3)
Press '^`'
# The first time takes a while without a graphics card.
Start-Sleep 4
Picture "7-overlay"
Check "the overlay starts a shell" ((Shells) -eq 4)
Press '^`'
$before = Windows
Press '^+,'
Start-Sleep 2
Picture "8-settings"
Check "the settings open" ((Windows) -eq $before + 1)
function Names {
    $is_term = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ProcessIdProperty), $term.Id
    $all = [System.Windows.Automation.Condition]::TrueCondition
    $windows = [System.Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $is_term)
    $windows | ForEach-Object { $_.FindAll("Descendants", $all) } | ForEach-Object { $_.Current.Name }
}
$term.Refresh()
for ($i = 0; $i -lt 30 -and (Names) -notcontains "Windows, finished"; $i++) { Start-Sleep 1 }
Picture "9-finished"
"Term names: $((Names | Select-Object -First 40) -join ' | ')"
Check "a long command in another tab is marked when it ends" ((Names) -contains "Windows, finished")
Check "Term still runs after that" (-not $term.HasExited)

# The installer runs over the open app, as an update would.
$setup = Start-Process build\Term-Setup.exe $quiet -Wait -PassThru
Check "it installs again over an open Term" ($setup.ExitCode -eq 0)
Get-Process Term -ErrorAction SilentlyContinue | Stop-Process -Force

# As when Term updates itself: the installer waits until Term has quit, and opens the new one.
$term = Start-Process $app -PassThru
Start-Sleep 5
$setup = Start-Process build\Term-Setup.exe ($quiet + "/UPDATE=$($term.Id)") -PassThru
Start-Sleep 5
Check "an update waits for Term" (-not $term.HasExited -and -not $setup.HasExited)
Stop-Process -Id $term.Id -Force
Check "an update finishes" ($setup.WaitForExit(60000) -and $setup.ExitCode -eq 0)
Start-Sleep 5
$new = Get-Process Term -ErrorAction SilentlyContinue
Check "an update opens Term again" ($new.Count -eq 1 -and $new.Id -ne $term.Id)
$new | Stop-Process -Force

# The two boxes in the installer.
function Install($more) {
    $setup = Start-Process build\Term-Setup.exe ($quiet + $more) -Wait -PassThru
    Check "the installer finishes again" ($setup.ExitCode -eq 0)
}
Install "/TASKS=desktop,login"
Check "the boxes add a desktop shortcut and start at login" ((Test-Path $desktop) -and (Starts-At-Login))
Install "/NOCANCEL"
Check "a silent install keeps both" ((Test-Path $desktop) -and (Starts-At-Login))
# As when the user turns it off in Term.
Remove-ItemProperty $run -Name Term
Install "/NOCANCEL"
Check "a silent install does not turn start at login on again" ((Test-Path $desktop) -and -not (Starts-At-Login))
$setup = Start-Process build\Term-Setup.exe -PassThru
Start-Sleep 6
Picture "10-setup"
(New-Object -ComObject WScript.Shell).AppActivate("Setup - Term") | Out-Null
Start-Sleep 1
Press '%n'
Picture "11-setup-ready"
Press '%i'
Start-Sleep 8
Picture "12-setup-done"
Press '%f'
Check "the installer finishes with its window" ($setup.WaitForExit(20000) -and $setup.ExitCode -eq 0)
Check "the boxes start with what is set" ((Test-Path $desktop) -and -not (Starts-At-Login))
Start-Sleep 5
Check "it opens Term at the end" (Get-Process Term -ErrorAction SilentlyContinue)
Get-Process Term | Stop-Process -Force

New-ItemProperty $run -Name Term -Value "`"$app`"" -Force | Out-Null
Start-Process "$env:LOCALAPPDATA\Programs\Term\unins000.exe" $quiet -Wait
# The uninstaller goes on for a moment as a copy of itself.
for ($i = 0; $i -lt 20 -and ((Test-Path $app) -or (Entry)); $i++) { Start-Sleep 1 }
Check "the app is gone" (-not (Test-Path $app))
Check "the Start menu and the desktop are clean" (-not (Test-Path $link) -and -not (Test-Path $desktop))
Check "Installed apps is clean" (-not (Entry))
Check "it no longer starts at login" (-not (Get-ItemProperty $run).Term)
