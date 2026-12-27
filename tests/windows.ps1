# Tries the Windows app like a person would: open, second double click, close, open again, quit.
# Usage: powershell -File tests/windows.ps1 <Rustflix.exe> <folder for pictures>
param([Parameter(Mandatory)][string]$App, [Parameter(Mandatory)][string]$Shots)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $Shots | Out-Null
$App = (Resolve-Path $App).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ('rustflix-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory $work | Out-Null
$port = 8090
$env:RUSTFLIX_PORT = $port; $env:RUSTFLIX_DATA_DIR = "$work\data"; $env:RUSTFLIX_MDNS = 'off'
if (-not $env:RUSTFLIX_HOST) { $env:RUSTFLIX_HOST = '127.0.0.1' }
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class W {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public struct R { public int L, T, Rt, B; }
}
'@
[W]::SetProcessDPIAware() | Out-Null
$problems = @()
function Check($name, $ok, $more) { $script:n++; "{0} {1}  {2}" -f $(if ($ok) { 'ok    ' } else { 'FAILED' }), $name, $more | Write-Host; if (-not $ok) { $script:problems += $name } }
function Until($seconds, [scriptblock]$what) { $end = (Get-Date).AddSeconds($seconds); while ((Get-Date) -lt $end) { $x = & $what; if ($x) { return $x }; Start-Sleep -Milliseconds 100 }; return $null }
function Window { [W]::FindWindow('RustflixWindow', [NullString]::Value) }
function Visible { $h = Window; $h -ne [IntPtr]::Zero -and [W]::IsWindowVisible($h) }
function Title { $s = New-Object Text.StringBuilder 200; [W]::GetWindowText((Window), $s, 200) | Out-Null; $s.ToString() }
function Ask($path) { try { Invoke-RestMethod "http://127.0.0.1:$port$path" -TimeoutSec 5 } catch { $null } }
function Picture($name) {
  $r = New-Object W+R; [W]::GetWindowRect((Window), [ref]$r) | Out-Null
  $b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $g = [Drawing.Graphics]::FromImage($b); $dc = $g.GetHdc()
  [W]::PrintWindow((Window), $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $b.Save((Join-Path $Shots "$name.png")); $b
}
function Parts($id) { @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$id").Count }

try {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  $first = Start-Process $App -PassThru
  Check 'a window opens' (Until 15 { Visible }) ("after {0:N1} s" -f $clock.Elapsed.TotalSeconds)
  $s = Until 30 { Ask '/api/settings' }
  Check 'the server answers' $s ("after {0:N1} s, {1}, {2}" -f $clock.Elapsed.TotalSeconds, $s.machine, $s.lan_url)
  Check 'the page comes from inside the program' ((Ask '/') -match 'Rustflix') ''
  # A slow machine shows the start screen for a while.
  $wait = [Diagnostics.Stopwatch]::StartNew()
  do {
    Start-Sleep 5
    $b = Picture '1-first'
    $colours = @{}; for ($x = 20; $x -lt $b.Width - 20; $x += 23) { for ($y = 60; $y -lt $b.Height - 20; $y += 23) { $colours[$b.GetPixel($x, $y).ToArgb()] = 1 } }
  } until ($colours.Count -gt 40 -or $wait.Elapsed.TotalSeconds -gt 45)
  Check 'the page is drawn in the window' ($colours.Count -gt 40) "$($colours.Count) colours, $($b.Width) x $($b.Height)"
  Check 'the window has the title of the page' ((Title) -match 'Rustflix') (Title)
  $data = Get-ChildItem "$work\data" | ForEach-Object Name
  Check 'data lies in its own folder' ($data -contains 'rustflix.db') ($data -join ', ')

  $second = Start-Process $App -PassThru
  Check 'a second double click ends at once' ($second.WaitForExit(8000)) ''
  Check '  and the first one goes on' (-not $first.HasExited -and (Visible)) ''

  [W]::PostMessage((Window), 0x10, 0, 0) | Out-Null                    # the X of the window
  Check 'closing hides the window' (Until 5 { -not (Visible) }) ''
  Check '  the server goes on' ((Ask '/api/settings') -and -not $first.HasExited) ''
  Check '  the page has given its memory back' (Until 10 { (Parts $first.Id) -eq 0 }) "$(Parts $first.Id) parts left"
  Start-Process $App | Out-Null
  Check 'another double click brings it back' (Until 8 { Visible }) ''
  Start-Sleep 5; Picture '2-again' | Out-Null
  [W]::PostMessage((Window), 0x111, 2, 0) | Out-Null                   # "Watch on another screen" in the menu
  Start-Sleep 4; Picture '3-devices' | Out-Null

  $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
  [W]::PostMessage((Window), 0x111, 3, 0) | Out-Null; Start-Sleep 1
  $entry = (Get-ItemProperty $run).Rustflix
  Check 'starts with Windows when asked to' ($entry -eq "`"$App`" --hidden") $entry
  [W]::PostMessage((Window), 0x111, 3, 0) | Out-Null; Start-Sleep 1
  Check '  and stops doing so' (-not (Get-ItemProperty $run).Rustflix) ''

  [W]::PostMessage((Window), 0x111, 4, 0) | Out-Null                   # Quit
  Check 'Quit ends the program' ($first.WaitForExit(12000)) "exit code $($first.ExitCode)"
  Check '  and the server' (-not (Ask '/api/sources')) ''

  $hidden = Start-Process $App '--hidden' -PassThru
  Check 'started with Windows, it stays in the background' ((Until 20 { Ask '/api/settings' }) -and -not (Visible)) ''
  [W]::PostMessage((Window), 0x111, 4, 0) | Out-Null
  Check '  and can be quit there' ($hidden.WaitForExit(12000)) ''

  # Another program has the wanted port.
  $other = New-Object Net.Sockets.TcpListener ([Net.IPAddress]::Loopback), $port; $other.Start()
  $third = Start-Process $App '--hidden' -PassThru
  $moved = Until 25 { try { Invoke-RestMethod "http://127.0.0.1:$($port + 1)/api/settings" -TimeoutSec 3 } catch { $null } }
  Check 'a taken port is no problem' $moved "went on to $($port + 1)"
  $other.Stop(); [W]::PostMessage((Window), 0x111, 4, 0) | Out-Null; $third.WaitForExit(12000) | Out-Null
} catch { $problems += "$_"; Write-Host "FAILED $_ $($_.ScriptStackTrace)" }
finally {
  Get-Process | Where-Object { $_.Path -eq $App } | Stop-Process -Force -ErrorAction SilentlyContinue
  if (Test-Path "$work\data\rustflix.log") { Copy-Item "$work\data\rustflix.log" (Join-Path $Shots 'log.txt') }
  Set-Content (Join-Path $Shots 'problems.txt') ($problems -join "`n")
}
if ($problems) { Write-Host "`n$($problems.Count) problem(s)"; exit 1 } else { Write-Host "`nEverything works." }
