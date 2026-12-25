param([string]$exe, [string]$label, [string]$pkg)
# THROWAWAY. Drives the real program through its accessibility tree, like a screen reader would.
$ErrorActionPreference = 'Continue'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
$A = [System.Windows.Automation.AutomationElement]
$T0 = Get-Date
function Say($s) { '[{0,7:n2}] {1}: {2}' -f ((Get-Date) - $T0).TotalSeconds, $label, $s | Write-Host }
$out = "$env:RUNNER_TEMP\shots"; mkdir $out -Force | Out-Null
function Shot($n) {
  try {
    $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
    $g = [System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen(0, 0, 0, 0, $i.Size); $i.Save("$out\$label-$n.png")
  } catch { Say "no screenshot: $_" }
}
$menu = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs"
$app = '0 Ztest app'
$lnk = "$menu\$app.lnk"
$dir = "$env:RUNNER_TEMP\ztest"; mkdir $dir -Force | Out-Null
Copy-Item C:\Windows\System32\hostname.exe "$dir\ztest.exe" -Force
$key = 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Ztest'
function Install-It {
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut($lnk); $s.TargetPath = "$dir\ztest.exe"; $s.Save()
  New-Item $key -Force | Out-Null
  Set-ItemProperty $key DisplayName $app; Set-ItemProperty $key UninstallString "`"$dir\un.cmd`""; Set-ItemProperty $key InstallLocation $dir
}
function Remove-It { Remove-Item $lnk -Force; Remove-Item $key -Recurse -Force }
$env:SMOOTH_HOME = "$env:RUNNER_TEMP\home-$label"; $env:SMOOTH_TEST = '1'
mkdir $env:SMOOTH_HOME -Force | Out-Null
function Win { $A::RootElement.FindFirst('Children', (New-Object System.Windows.Automation.AndCondition (New-Object System.Windows.Automation.PropertyCondition $A::ClassNameProperty, 'SmoothShell'), (New-Object System.Windows.Automation.PropertyCondition $A::NameProperty, 'Smooth'))) }
function All { $w = Win; if ($w) { $w.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) } }
function Find($n) { All | Where-Object { $_.Current.Name -eq $n } | Select-Object -First 1 }
function Press($n) {
  for ($t = 0; $t -lt 30; $t++) {
    $e = All | Where-Object { $_.Current.Name -eq $n -and $_.Current.ControlType.ProgrammaticName -ne 'ControlType.Group' } | Select-Object -First 1
    if ($e) {
      $p = $null
      if ($e.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $p.Invoke(); return $true }
      if ($e.TryGetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p)) { $p.Select(); return $true }
    }
    Start-Sleep -Milliseconds 100
  }
  Say "!! nothing called '$n' to press"; $false
}
$field = 'Search apps, files and the web'
function Is-Open { [bool](Find $field) }
function Open-Start { if (-not (Is-Open)) { Press 'Start' | Out-Null; for ($t = 0; $t -lt 30 -and -not (Is-Open); $t++) { Start-Sleep -Milliseconds 100 } } }
function Close-Start { if (Is-Open) { [void][U]::PostMessage([IntPtr](Win).Current.NativeWindowHandle, 0x100, [IntPtr]0x1B, [IntPtr]0); Start-Sleep -Milliseconds 900; if (Is-Open) { Say '!! Start did not close' } } }
function Enter-Text($s) { $p = (Find $field).GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern); $p.SetValue($s); Start-Sleep -Milliseconds 400 }
function In-Start($n) { [bool](All | Where-Object { $_.Current.Name -eq $n }) }
function In-Search($n) { [bool](All | Where-Object { $_.Current.Name -eq "$n. App" }) }
function Look($when, $n = $app, $shot = $null) {
  Open-Start; Start-Sleep -Milliseconds 1500
  $s = In-Start $n; if ($shot) { Shot "$shot-start" }
  Enter-Text $n; $f = In-Search $n; if ($shot) { Shot "$shot-search" }
  Enter-Text ''; Close-Start
  Say "SEEN $when | '$n' in Start: $s | in search: $f"
}
function Alive { $p = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue; [bool]$p }
function Cpu { (Get-Process -Id $proc.Id).TotalProcessorTime.TotalMilliseconds }
function Start-Smooth($config) {
  Set-Content "$env:SMOOTH_HOME\config.toml" $config -Encoding ascii
  $script:proc = Start-Process $exe -PassThru -RedirectStandardError "$env:SMOOTH_HOME\err.txt"
  for ($t = 0; $t -lt 100 -and -not (Find 'Start'); $t++) { Start-Sleep -Milliseconds 200 }
  $there = [bool](Find 'Start'); Say "started, bar is there: $there"; Start-Sleep 8
  if (-not $there) {
    Say "errors: $(Get-Content "$env:SMOOTH_HOME\err.txt" -Raw)"; Say "files: $((Get-ChildItem $env:SMOOTH_HOME).Name -join ', ')"
    $A::RootElement.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { Say "window: $($_.Current.ClassName) | $($_.Current.Name) | $($_.Current.ProcessId) (ours: $($proc.Id))"; if ($_.Current.ProcessId -eq $proc.Id) { $_.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object { Say "   text: $($_.Current.Name)" } } }
    Shot 'nobar'; exit 0
  }
}
Add-Type 'using System; using System.Runtime.InteropServices; public class U { [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr h); [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr h); }'
function Bar-There { [U]::IsWindowVisible([U]::FindWindow('Shell_TrayWnd', $null)) }
Say "Windows taskbar visible before anything: $(Bar-There)"
if (Get-Process WWAHost, UserOOBEBroker, WebExperienceHostApp -ErrorAction SilentlyContinue) {
  Say "closing the first-run screen: $((Get-Process WWAHost, UserOOBEBroker, WebExperienceHostApp -ErrorAction SilentlyContinue).Name -join ', ')"
}
if ((Get-CimInstance Win32_OperatingSystem).Caption -like '*Windows 11*') {
  reg add HKLM\SOFTWARE\Policies\Microsoft\Windows\OOBE /v DisablePrivacyExperience /t REG_DWORD /d 1 /f | Out-Null
  reg add HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System /v EnableFirstLogonAnimation /t REG_DWORD /d 0 /f | Out-Null
  reg add HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\UserProfileEngagement /v ScoobeSystemSettingEnabled /t REG_DWORD /d 0 /f | Out-Null
  reg add HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Privacy /v PrivacyConsentStatus /t REG_DWORD /d 1 /f | Out-Null
  Get-Process WWAHost, UserOOBEBroker, CloudExperienceHost*, WebExperienceHostApp, SystemPropertiesComputerName, SystemPropertiesRemote -ErrorAction SilentlyContinue | Stop-Process -Force
  Get-Process explorer | Stop-Process -Force; Start-Sleep 6
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
  Start-Sleep 12
  Shot '0-desktop'; Say "processes: $((Get-Process | Select-Object -Unique Name).Name -join ' ')"
}
$plain = "[general]`nwelcomed = true`nupdates = false`n"

Install-It; Start-Sleep 6
Start-Smooth $plain
Look 'installed before the start' $app 'a'
Say '--- 1. uninstalled by somebody else: the shortcut and the entry are gone'
Remove-It
Start-Sleep 1; Look 'about 1 s later'
Start-Sleep 12; Look 'some 20 s later' $app 'b'
Start-Sleep 20; Look 'some 45 s later'
Say '--- 2. installed again while Smooth runs'
Install-It; Start-Sleep 12; Look 'some 14 s later'
Say '--- 3. uninstalled from the menu of Smooth, but the uninstaller is cancelled'
Set-Content "$dir\un.cmd" "@exit /b 1" -Encoding ascii
function Uninstall-Inside { Open-Start; Start-Sleep 1; Enter-Text $app; $ok = Press ("Uninstall" + [char]0x2026); Start-Sleep -Milliseconds 500; $ok = (Press 'Uninstall') -and $ok; Say "asked Smooth to uninstall: $ok" }
Uninstall-Inside; Start-Sleep 12; Look 'after a cancelled uninstall'
Say '--- 4. uninstalled from the menu of Smooth for real'
Set-Content "$dir\un.cmd" "@del `"$lnk`"`r`n@reg delete HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Ztest /f" -Encoding ascii
Uninstall-Inside; 1..4 | ForEach-Object { Look "after the uninstall, look no. $_" }; Start-Sleep 12; Look 'some 12 s after that'
Say '--- 5. a package comes and goes'
powershell -NoProfile -Command "Add-AppxPackage -Register '$pkg'"; Start-Sleep 8; Look 'package installed' 'Ztest package'
powershell -NoProfile -Command "Get-AppxPackage Ztest.Package | Remove-AppxPackage"; Start-Sleep 8; Look 'package removed' 'Ztest package'
Say '--- 6. results on the screen while the app goes'
Install-It; Start-Sleep 12; Look 'installed again'
Open-Start; Start-Sleep 1; Enter-Text $app; Say "in the open results: $(In-Search $app)"
Remove-It; Start-Sleep 14; Say "SEEN in the same open results 14 s after it went: $(In-Search $app)"; Shot 'c-results'
Enter-Text ''; Close-Start
Say '--- 7. a burst: 40 shortcuts come and go, with Start open'
Open-Start; $c = Cpu
1..40 | ForEach-Object { Set-Content "$menu\Zburst $_.url" "[InternetShortcut]`nURL=file:///C:/" ; Copy-Item "$menu\Zburst $_.url" "$menu\Zburst $_.lnk" }
Remove-Item "$menu\Zburst *"; Start-Sleep 15
Say ("alive: {0}, processor time over it all: {1:n0} ms" -f (Alive), ((Cpu) - $c)); Close-Start
Say '--- 8. Explorer is restarted, then an app goes'
Install-It; Start-Sleep 12; Look 'installed again'
Get-Process explorer | Stop-Process -Force; Start-Sleep 6
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
Start-Sleep 15; Look 'after Explorer restarted'
Remove-It; Start-Sleep 14; Look 'some 14 s after it went'
Say '--- 9. idle'
Start-Sleep 20; $c = Cpu; $th = (Get-Process -Id $proc.Id).Threads.Count; Start-Sleep 60
$p = Get-Process -Id $proc.Id
Say ("processor time in 60 s of idling: {0:n0} ms, {1} threads, {2} handles, {3:n1} MB private" -f ((Cpu) - $c), $th, $p.HandleCount, ($p.PrivateMemorySize64 / 1MB))
Say '--- 10. pinned to Start in the settings, uninstalled by somebody else, then taskkill /F'
Start-Process $exe -ArgumentList '--quit' -Wait; Start-Sleep 5
Say "ended by --quit: $(-not (Alive)); Windows taskbar visible: $(Bar-There)"
Say "crash.txt: $(Test-Path "$env:SMOOTH_HOME\crash.txt")"
Install-It; Start-Sleep 6
$id = (New-Object -ComObject Shell.Application).NameSpace('shell:AppsFolder').Items() | Where-Object Name -eq $app | ForEach-Object Path
Say "its id: $id"
Start-Smooth ($plain + "[bar]`nstart_pins = ['$id']`n")
Look 'pinned'
Remove-It; Start-Sleep 14; Open-Start; Start-Sleep 1
Say "names in Start with 'test' in them: $((All | ForEach-Object { $_.Current.Name } | Where-Object { $_ -like '*test*' }) -join ' / ')"; Shot 'd-pinned'
Close-Start
Say "settings kept the pin: $([bool](Select-String -Path "$env:SMOOTH_HOME\config.toml" -Pattern 'ztest' -Quiet))"
taskkill /F /PID $proc.Id | Out-Null; Start-Sleep 12
Say "after taskkill /F the Windows taskbar is visible: $(Bar-There); something left to put back: $(Test-Path "$env:SMOOTH_HOME\taskbar.txt")"
Say "crash.txt: $(Test-Path "$env:SMOOTH_HOME\crash.txt")"
Say '--- 11. Explorer hangs while Smooth starts'
Remove-Item $lnk, $key -Recurse -Force -ErrorAction SilentlyContinue; Install-It; Start-Sleep 6
$e = Get-Process explorer | Select-Object -First 1
[void][U]::NtSuspendProcess($e.Handle)
$t = Get-Date
Start-Smooth $plain
Say ("with Explorer frozen, Start and search work: {0:n1} s after the start" -f ((Get-Date) - $t).TotalSeconds)
Look 'while Explorer hangs' $app 'e'
[void][U]::NtResumeProcess($e.Handle); Start-Sleep 5
Remove-It; Start-Sleep 14; Look 'Explorer goes on, and the app went 14 s ago'
Start-Process $exe -ArgumentList '--quit' -Wait; Start-Sleep 5
Say "ended by --quit: $(-not (Alive)); Windows taskbar visible: $(Bar-There); crash.txt: $(Test-Path "$env:SMOOTH_HOME\crash.txt")"
Remove-Item $lnk, $key -Recurse -Force -ErrorAction SilentlyContinue
Say 'done'
exit 0
