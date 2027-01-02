# Installs ymd and takes it away for real, as a person does, and looks at what is left
# (docs/specs/desinstalar.md). release.yml runs it with the installer that it has just built.
#
#   pwsh scripts/check-uninstall.ps1 -Installer <ymd_x.y.z_x64-setup.exe> [-Only marked,silent]
#
# It deletes whatever ymd has on the computer, its keys and its link with the browsers: it only runs
# on a machine of GitHub, which is thrown away afterwards.
param(
  [Parameter(Mandatory)][string]$Installer,
  [string[]]$Only = @()
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
  throw 'This deletes the ymd of whoever runs it: it only works on a machine of GitHub.'
}

$Id = 'com.ymd.app'
$Program = Join-Path $env:LOCALAPPDATA 'ymd'
$Exe = Join-Path $Program 'ymd.exe'
$Uninstaller = Join-Path $Program 'uninstall.exe'
$Data = Join-Path $env:APPDATA $Id
$Window = Join-Path $env:LOCALAPPDATA $Id
$Tools = Join-Path $Program 'bin'
$Song = Join-Path $Data 'karaoke\0a1b2c'
$FormerInstaller = Join-Path ([IO.Path]::GetTempPath()) 'ymd-0.1.0-updater-abc123'
$Uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\ymd'
$Hosts = 'Google\Chrome', 'BraveSoftware\Brave-Browser', 'Microsoft\Edge', 'Chromium', 'Vivaldi' |
  ForEach-Object { "HKCU:\Software\$_\NativeMessagingHosts\com.ymd.cookies" }
$Offers = 'Google\Chrome', 'BraveSoftware\Brave-Browser', 'Microsoft\Edge' |
  ForEach-Object { "HKCU:\Software\$_\Extensions\hhojlkpllmndkaolmebblijfcjkjpdpi" }

# ───────────── What is on the screen ─────────────

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Screen {
  delegate bool Each(IntPtr window, IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr data);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Each each, IntPtr data);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr window);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder text, int size);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr a, StringBuilder b);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr a, IntPtr b);
  [DllImport("user32.dll")] static extern IntPtr GetDlgItem(IntPtr window, int id);

  const uint GetText = 0x0D, Click = 0xF5, IsChecked = 0xF0;

  public static string TextOf(IntPtr window) {
    var text = new StringBuilder(2048);
    SendMessageW(window, GetText, (IntPtr)text.Capacity, text);
    return text.ToString();
  }

  static string ClassOf(IntPtr window) {
    var name = new StringBuilder(64);
    GetClassNameW(window, name, name.Capacity);
    return name.ToString();
  }

  /// The windows that some processes show, the one on top first.
  public static List<IntPtr> Of(uint[] processes) {
    var found = new List<IntPtr>();
    EnumWindows((window, _) => {
      uint process;
      GetWindowThreadProcessId(window, out process);
      if (IsWindowVisible(window) && ClassOf(window) == "#32770" && Array.IndexOf(processes, process) >= 0) found.Add(window);
      return true;
    }, IntPtr.Zero);
    return found;
  }

  /// Everything that can be read or pressed in a window.
  public static List<IntPtr> In(IntPtr window) {
    var found = new List<IntPtr>();
    EnumChildWindows(window, (child, _) => { if (IsWindowVisible(child)) found.Add(child); return true; }, IntPtr.Zero);
    return found;
  }

  /// Whether that button is there and can be pressed.
  public static bool Has(IntPtr window, int button) {
    var found = GetDlgItem(window, button);
    return found != IntPtr.Zero && IsWindowVisible(found) && IsWindowEnabled(found);
  }

  public static void Press(IntPtr window, int button) { PostMessageW(GetDlgItem(window, button), Click, IntPtr.Zero, IntPtr.Zero); }
  public static void PressIt(IntPtr control) { SendMessageW(control, Click, IntPtr.Zero, IntPtr.Zero); }
  public static bool Checked(IntPtr control) { return (long)SendMessageW(control, IsChecked, IntPtr.Zero, IntPtr.Zero) == 1; }
}
'@

# The buttons of a message, and «Next» of the uninstaller, which is also the one that closes it.
$OK = 1; $Cancel = 2; $Abort = 3; $Retry = 4; $Ignore = 5; $Next = 1
# The one of a message that has no other.
$TheOnlyOne = 2

function Wait-For([string]$What, [scriptblock]$Is, [int]$Seconds = 40) {
  $until = [DateTime]::UtcNow.AddSeconds($Seconds)
  while ([DateTime]::UtcNow -lt $until) {
    $found = & $Is
    if ($found) { return $found }
    Start-Sleep -Milliseconds 100
  }
  throw "it waited $Seconds s for: $What"
}

# Its main window has the page inside, and a message has the question.
function Get-Main($Process) {
  foreach ($window in [Screen]::Of(@([uint32]$Process.Id))) {
    if ([Screen]::In($window).Count -gt 6) { return $window }
  }
}
function Get-Message($Process) {
  foreach ($window in [Screen]::Of(@([uint32]$Process.Id))) {
    if ([Screen]::In($window).Count -le 6) { return $window }
  }
}
function Get-Text($Window) { ([Screen]::In($Window) | ForEach-Object { [Screen]::TextOf($_) }) -join ' | ' }

# Waits for a message, says what it reads and presses a button.
function Answer($Process, [string]$Expected, [int]$Button, [int]$Seconds = 40) {
  $message = Wait-For "the message «$Expected»" { Get-Message $Process } $Seconds
  $text = Get-Text $message
  Write-Host "    it says: $($text -replace '\s+', ' ')"
  Check "the message is about «$Expected»" ($text -match $Expected)
  Check 'it has that button' ([Screen]::Has($message, $Button))
  [Screen]::Press($message, $Button)
  [void](Wait-For 'the message to go' { (Get-Message $Process) -ne $message })
}

# ───────────── What is in the computer ─────────────

$script:Failed = @()
$script:Scenario = ''
function Check([string]$What, [bool]$Is) {
  Write-Host ("  {0} {1}" -f $(if ($Is) { 'ok  ' } else { 'FAIL' }), $What)
  if (-not $Is) { $script:Failed += "$($script:Scenario): $What" }
}

function Get-Keys { @(cmdkey /list | Select-String 'target=(.+)$' | ForEach-Object { $_.Matches[0].Groups[1].Value.Trim() }) }

# Everything with the name of ymd that somebody could find, except what was there before.
function Get-Traces {
  $places = $env:APPDATA, $env:LOCALAPPDATA, [IO.Path]::GetTempPath(), [Environment]::GetFolderPath('Desktop')
  $files = Get-ChildItem -LiteralPath $places -Recurse -Force -Depth 6 -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -match '(^|[^a-z])ymd([^a-z]|$)' -and $_.FullName -notlike "$env:GITHUB_WORKSPACE*" } |
    ForEach-Object FullName
  $registry = Get-ChildItem -Path 'HKCU:\Software' -Recurse -Depth 6 -ErrorAction SilentlyContinue |
    Where-Object { $_.PSChildName -match '(^|[^a-z])ymd([^a-z]|$)' } | ForEach-Object Name
  $offers = $Offers | Where-Object { Test-Path $_ }
  $keys = Get-Keys | Where-Object { $_ -match '\.ymd$' }
  @($files) + @($registry) + @($offers) + @($keys) | Where-Object { $_ } | Sort-Object -Unique
}

# ───────────── What a person does ─────────────

$Spanish = 1034; $English = 1033
function Install-Ymd([int]$Language = $Spanish) {
  $setup = Start-Process -FilePath $Installer -ArgumentList '/S' -PassThru -Wait
  # In silence nobody is asked for it, and then whatever comes next does.
  Set-ItemProperty 'HKCU:\Software\ymd\ymd' 'Installer Language' "$Language" -Type String
  Check 'it installs' ($setup.ExitCode -eq 0 -and (Test-Path $Exe))
}

# Opens ymd until it has made its folders and its window, and leaves it open.
function Open-Ymd {
  $ymd = Start-Process -FilePath $Exe -PassThru
  [void](Wait-For 'ymd to open' { (Test-Path (Join-Path $Data 'history.sqlite3')) -and (Test-Path (Join-Path $Window 'EBWebView\Default')) })
  Start-Sleep -Seconds 2
  $ymd
}
function Close-Ymd {
  Get-Process -Name ymd -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe } | Stop-Process -Force
  [void](Wait-For 'ymd and its window to close' {
      $open = Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe' OR Name = 'ymd.exe'"
      -not ($open | Where-Object { $_.ExecutablePath -eq $Exe -or $_.CommandLine -like "*$Id*" })
    })
}

# One thing of each kind, besides what ymd made itself.
function Add-Things {
  New-Item -ItemType Directory -Force $Tools, $Song, $FormerInstaller, (Join-Path $Tools '.ymd-work-node-1') | Out-Null
  Set-Content (Join-Path $Tools 'yt-dlp.exe') 'a tool'
  Set-Content (Join-Path $Tools 'ymd-karaoke.exe.old') 'an add-on'
  Set-Content (Join-Path $Song 'song.json') '{}'
  Set-Content (Join-Path $FormerInstaller 'ymd-0.1.0-installer.exe') 'an installer'
  cmdkey /generic:'cookie-jar-key.ymd' /user:'cookie-jar-key' /pass:'made-up' | Out-Null
  cmdkey /generic:'twitch.ymd' /user:'twitch' /pass:'made-up' | Out-Null
  # Another program with a name that ends the same.
  cmdkey /generic:'somebody.other.ymd' /user:'somebody' /pass:'made-up' | Out-Null
}
$AnotherKey = 'somebody.other.ymd'

# Starts the uninstaller. `_?=` makes it run where it is, and not from a copy: that way it can be
# waited for, and it says how it ended. It does not delete itself.
function Start-Uninstaller([string]$Arguments = '') {
  Start-Process -FilePath $Uninstaller -ArgumentList "$Arguments _?=$Program".Trim() -PassThru
}
function Get-Box($Process) {
  $main = Wait-For 'the uninstaller' { Get-Main $Process }
  Wait-For 'its checkbox' { [Screen]::In($main) | Where-Object { [Screen]::TextOf($_) -match 'add-ons' } | Select-Object -First 1 }
}
function Confirm-Uninstall($Process) {
  $main = Get-Main $Process
  [void](Wait-For 'its button' { [Screen]::Has($main, $Next) })
  [Screen]::Press($main, $Next)
}
# The last page closes with the same button.
function Close-Uninstaller($Process, [int]$Button = $Next) {
  [void](Wait-For 'it to end' {
      if ($Process.HasExited) { return $true }
      $main = Get-Main $Process
      if ($main -and [Screen]::Has($main, $Button) -and -not (Get-Message $Process)) { [Screen]::Press($main, $Button) }
      Start-Sleep -Milliseconds 400
      $Process.HasExited
    })
}
function Remove-TheRest {
  # What `_?=` leaves of the uninstaller: nobody else runs it that way.
  Remove-Item -Force $Uninstaller -ErrorAction SilentlyContinue
  if ((Test-Path $Program) -and -not (Get-ChildItem -Force $Program)) { Remove-Item $Program }
}
function Check-NothingLeft {
  Remove-TheRest
  $left = @(Get-Traces | Where-Object { $_ -notin $script:Before -and $_ -ne $AnotherKey })
  $left | Select-Object -First 30 | ForEach-Object { Write-Host "    left: $_" }
  Check 'nothing of ymd is left' ($left.Count -eq 0)
  Check 'the key of another program stays' ((Get-Keys) -contains $AnotherKey)
}
function Check-StillInstalled {
  Check 'the program is in its place' ((Test-Path $Exe) -and (Test-Path $Uninstall))
  Check 'the browsers still offer the extension' (@($Offers | Where-Object { Test-Path $_ }).Count -eq $Offers.Count)
}
function Check-DataStays {
  Check 'the catalog stays' (Test-Path (Join-Path $Data 'history.sqlite3'))
  Check 'the tools stay' (Test-Path (Join-Path $Tools 'yt-dlp.exe'))
  Check 'the songs stay' (Test-Path (Join-Path $Song 'song.json'))
  Check 'the keys stay' (@(Get-Keys | Where-Object { $_ -match '^(cookie-jar-key|twitch)\.ymd$' }).Count -eq 2)
}

# ───────────── The scenarios ─────────────

$Scenarios = [ordered]@{
  # What **Quitar ymd** starts: ymd open, and the checkbox already checked.
  marked             = {
    [void](Open-Ymd)
    Write-Host '  what ymd and its window make:'
    Get-ChildItem -Force $Data, $Window, (Join-Path $Window 'EBWebView') | ForEach-Object { Write-Host "    $($_.FullName)" }
    Check 'the browsers know the host' (Test-Path $Hosts[0])
    Add-Things
    $it = Start-Uninstaller '/DELETEAPPDATA'
    $box = Get-Box $it
    Check 'it says what it deletes' ([Screen]::TextOf($box) -eq 'Borrar también herramientas, add-ons, cuentas y ajustes')
    Check 'its checkbox comes checked' ([Screen]::Checked($box))
    Confirm-Uninstall $it
    Answer $it 'ymd' $OK
    Close-Uninstaller $it
    Check 'it ends well' ($it.ExitCode -eq 0)
    Check-NothingLeft
  }

  unmarked           = {
    [void](Open-Ymd); Close-Ymd; Add-Things
    $it = Start-Uninstaller
    Check 'its checkbox comes without checking' (-not [Screen]::Checked((Get-Box $it)))
    Confirm-Uninstall $it
    Close-Uninstaller $it
    Remove-TheRest
    Check 'the program is gone' (-not (Test-Path $Exe) -and -not (Test-Path $Uninstall))
    Check 'the browsers do not know ymd any more' (@($Hosts + $Offers | Where-Object { Test-Path $_ }).Count -eq 0)
    Check-DataStays
    Install-Ymd
    [void](Open-Ymd); Close-Ymd
    Check-DataStays
  }

  # An update, and somebody who installs it again by hand without reading.
  over_another       = {
    [void](Open-Ymd); Close-Ymd; Add-Things
    foreach ($arguments in '/S', '/P /UPDATE /R') {
      $setup = Start-Process -FilePath $Installer -ArgumentList $arguments -PassThru
      [void](Wait-For 'the installer to end' { $setup.HasExited } 90)
      Check "«$arguments» ends well" ($setup.ExitCode -eq 0)
      Close-Ymd
      Check-DataStays
    }
    $it = Start-Uninstaller '/P /UPDATE /DELETEAPPDATA'
    [void](Wait-For 'the uninstaller to end' { $it.HasExited })
    Check-DataStays
  }

  # Something holds ymd without being a program that can be closed.
  open_then_closed   = {
    [void](Open-Ymd); Close-Ymd; Add-Things
    $lock = [IO.File]::Open((Join-Path $Data 'open.lock'), 'Open', 'ReadWrite', 'ReadWrite')
    $lock.Lock(0, 1)
    $ymd = Start-Process -FilePath $Exe -PassThru
    $says = Wait-For 'ymd to say that it is being removed' { [Screen]::Of(@([uint32]$ymd.Id)) | Select-Object -First 1 }
    Write-Host "    ymd says: $((Get-Text $says) -replace '\s+', ' ')"
    Close-Ymd
    $it = Start-Uninstaller '/DELETEAPPDATA'
    [void](Get-Box $it)
    Confirm-Uninstall $it
    [void](Wait-For 'the message' { Get-Message $it })
    Check-StillInstalled
    Check-DataStays
    Check 'the browsers still know ymd' (Test-Path $Hosts[0])
    $lock.Dispose()
    Answer $it 'reloj' $Retry
    Close-Uninstaller $it
    Check 'it ends well' ($it.ExitCode -eq 0)
    Check-NothingLeft
  }

  blocked_then_retry = {
    [void](Open-Ymd); Close-Ymd; Add-Things
    $held = [IO.File]::Open((Join-Path $Tools 'yt-dlp.exe'), 'Open', 'Read', 'None')
    $it = Start-Uninstaller '/DELETEAPPDATA'
    [void](Get-Box $it)
    Confirm-Uninstall $it
    [void](Wait-For 'the message' { Get-Message $it })
    Check 'the program is in its place' (Test-Path $Exe)
    $held.Dispose()
    Answer $it 'Omitir' $Retry
    Close-Uninstaller $it
    Check 'it ends well' ($it.ExitCode -eq 0)
    Check-NothingLeft
  }

  # In English, and the others in Spanish.
  skip               = {
    Install-Ymd $English
    [void](Open-Ymd); Close-Ymd; Add-Things
    $tool = Join-Path $Tools 'yt-dlp.exe'
    $held = [IO.File]::Open($tool, 'Open', 'Read', 'None')
    $it = Start-Uninstaller '/DELETEAPPDATA'
    [void](Get-Box $it)
    Confirm-Uninstall $it
    Answer $it 'Ignore' $Ignore
    Close-Uninstaller $it
    Check 'the program is gone' (-not (Test-Path $Exe) -and -not (Test-Path $Uninstall))
    Check 'what could not be deleted stays' (Test-Path $tool)
    Check 'the rest is gone' (-not (Test-Path $Song) -and @(Get-Keys | Where-Object { $_ -match 'cookie-jar-key' }).Count -eq 0)
    $held.Dispose()
  }

  cancel             = {
    [void](Open-Ymd); Close-Ymd; Add-Things
    $held = [IO.File]::Open((Join-Path $Tools 'yt-dlp.exe'), 'Open', 'Read', 'None')
    $it = Start-Uninstaller '/DELETEAPPDATA'
    [void](Get-Box $it)
    Confirm-Uninstall $it
    Answer $it 'Omitir' $Abort
    Write-Host "    then: $((Get-Text (Get-Main $it)) -replace '\s+', ' ')"
    Close-Uninstaller $it $Cancel
    Check 'it says that it did not end' ($it.ExitCode -ne 0)
    Check-StillInstalled
    $held.Dispose()
    [void](Open-Ymd); Close-Ymd
    Check 'ymd opens again' $true
  }

  silent             = {
    [void](Open-Ymd); Add-Things
    $it = Start-Uninstaller '/S'
    [void](Wait-For 'it to end' { $it.HasExited })
    Check '/S ends well' ($it.ExitCode -eq 0)
    Check '/S takes the program away' (-not (Test-Path $Exe))
    Check-DataStays

    Install-Ymd
    $held = [IO.File]::Open((Join-Path $Tools 'yt-dlp.exe'), 'Open', 'Read', 'None')
    $it = Start-Uninstaller '/S /DELETEAPPDATA'
    [void](Wait-For 'it to end' { $it.HasExited })
    Check 'if it cannot, it says so' ($it.ExitCode -ne 0)
    Check-StillInstalled
    $held.Dispose()

    Add-Things
    $it = Start-Uninstaller '/S /DELETEAPPDATA'
    [void](Wait-For 'it to end' { $it.HasExited })
    Check '/S /DELETEAPPDATA ends well' ($it.ExitCode -eq 0)
    Check-NothingLeft
  }

  # A video that ymd saved in its folder, when the system has no other place for it.
  downloads_stay     = {
    [void](Open-Ymd); Close-Ymd; Add-Things
    $video = Join-Path $Data 'holidays.mp4'
    Set-Content $video 'a video'
    $it = Start-Uninstaller '/DELETEAPPDATA'
    [void](Get-Box $it)
    Confirm-Uninstall $it
    Answer $it 'no reconoce' $TheOnlyOne
    Close-Uninstaller $it
    Check 'the video stays' (Test-Path $video)
    Check 'it is the only thing that does' (@(Get-ChildItem -Force $Data).Count -eq 1 -and -not (Test-Path $Window))
  }
}

# Each one begins without ymd, whatever the one before did.
function Reset-Computer {
  Close-Ymd
  Get-Process -Name uninstall -ErrorAction SilentlyContinue | Stop-Process -Force
  foreach ($path in @($Program, $Data, $Window, $FormerInstaller, $Uninstall, 'HKCU:\Software\ymd') + $Hosts + $Offers) {
    if (Test-Path $path) { Remove-Item -Recurse -Force $path }
  }
  foreach ($key in Get-Keys | Where-Object { $_ -match '\.ymd$' }) {
    cmdkey /delete:$key | Out-Null
  }
}

$unknown = @($Only | Where-Object { $_ -notin $Scenarios.Keys })
if ($unknown) { throw "there is no scenario called: $($unknown -join ', ')" }
$Chosen = @($Scenarios.Keys | Where-Object { -not $Only.Count -or $_ -in $Only })

$script:Before = @(Get-Traces)
$script:Before | ForEach-Object { Write-Host "there before: $_" }
foreach ($name in $Chosen) {
  $script:Scenario = $name
  Write-Host "::group::$name"
  $started = [DateTime]::UtcNow
  try {
    Reset-Computer
    Install-Ymd
    & $Scenarios[$name]
  } catch {
    Check "it went to the end: $($_.Exception.Message) ($($_.InvocationInfo.ScriptLineNumber))" $false
  }
  Write-Host ('  {0:n1} s' -f ([DateTime]::UtcNow - $started).TotalSeconds)
  Write-Host '::endgroup::'
}
Reset-Computer

if ($script:Failed.Count) {
  $script:Failed | ForEach-Object { Write-Host "::error::$_" }
  exit 1
}
Write-Host "All of it: $($Chosen.Count) scenarios."
