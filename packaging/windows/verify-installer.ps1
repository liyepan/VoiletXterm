param(
  [Parameter(Mandatory=$true)][string]$Installer
)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public class VxInstaller {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr h, EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  public class Ctl { public IntPtr H; public string Text; public string Class; }
  public static string Text(IntPtr h) { var s = new StringBuilder(1024); GetWindowText(h, s, s.Capacity); return s.ToString(); }
  public static string Class(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, s.Capacity); return s.ToString(); }
  public static IntPtr Main(uint[] pids) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (Array.IndexOf(pids, p) >= 0 && IsWindowVisible(h) && Class(h) == "#32770") {
        RECT r; GetWindowRect(h, out r);
        if (r.R-r.L > 200 && r.B-r.T > 150) { found=h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static IntPtr FindTitled(uint[] pids, string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h,l) => {
      uint p; GetWindowThreadProcessId(h,out p);
      if (Array.IndexOf(pids,p) >= 0 && IsWindowVisible(h) && Class(h)=="#32770" && Text(h).Contains(title)) {
        found=h; return false;
      }
      return true;
    },IntPtr.Zero);
    return found;
  }
  public static List<Ctl> Children(IntPtr main) {
    var list = new List<Ctl>();
    EnumChildWindows(main, (h,l) => {
      if (IsWindowVisible(h)) {
        string t=Text(h);
        if (!string.IsNullOrEmpty(t)) list.Add(new Ctl { H=h, Text=t, Class=Class(h) });
      }
      return true;
    }, IntPtr.Zero);
    return list;
  }
}
"@

$utf8 = [Text.Encoding]::UTF8
function Chinese([string]$hex) {
  $chars = foreach ($part in $hex.Split(' ')) { [char][Convert]::ToInt32($part,16) }
  -join $chars
}
$expected = (Chinese "542F 52A8") + " VoiletXterm"
$dir = Join-Path (Get-Location) "windows-smoke"
New-Item -ItemType Directory -Force -Path $dir | Out-Null

function Get-SetupMain($proc) {
  $pids = @(Get-Process | Where-Object {
    $_.Id -eq $proc.Id -or ($_.Path -and ($_.ProcessName -like "*setup*" -or $_.ProcessName -like "Au_*" -or $_.ProcessName -eq "_iu14*"))
  } | ForEach-Object { [uint32]$_.Id })
  return [VxInstaller]::Main([uint32[]]$pids)
}
function Show-Controls($h, [string]$label) {
  Write-Output "===VX_INSTALLER $label=== title='$([VxInstaller]::Text($h))'"
  foreach ($c in [VxInstaller]::Children($h)) {
    Write-Output ("  [{0}] {1}" -f $c.Class, ($c.Text -replace "\r?\n"," / "))
  }
}
function Capture-Installer($h, [string]$name) {
  [void][VxInstaller]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0001 -bor 0x0002 -bor 0x0040)
  [void][VxInstaller]::SetForegroundWindow($h)
  Start-Sleep -Seconds 2
  $r = New-Object VxInstaller+RECT
  [void][VxInstaller]::GetWindowRect($h, [ref]$r)
  $bmp = New-Object System.Drawing.Bitmap(($r.R-$r.L), ($r.B-$r.T))
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
  $g.Dispose()
  $path = Join-Path $dir "$name.jpg"
  $codec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq "image/jpeg" }
  $ep = New-Object System.Drawing.Imaging.EncoderParameters(1)
  $ep.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter([System.Drawing.Imaging.Encoder]::Quality, [long]88)
  $bmp.Save($path, $codec, $ep)
  $bmp.Dispose()
  $b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($path))
  Write-Output "===VX_IMG_BEGIN $name.jpg bytes=$((Get-Item $path).Length) b64len=$($b64.Length)==="
  for ($i=0; $i -lt $b64.Length; $i += 200) {
    Write-Output $b64.Substring($i, [Math]::Min(200, $b64.Length-$i))
  }
  Write-Output "===VX_IMG_END $name.jpg==="
}
function Click-Next($h) {
  $b = [VxInstaller]::GetDlgItem($h, 1)
  if ($b -eq [IntPtr]::Zero) { throw "Installer Next button not found" }
  for ($k=0; $k -lt 20 -and -not [VxInstaller]::IsWindowEnabled($b); $k++) { Start-Sleep -Milliseconds 250 }
  # WM_COMMAND / BN_CLICKED, IDOK
  [void][VxInstaller]::PostMessage($h, 0x0111, [IntPtr]1, $b)
}

function Get-Uninstaller {
  # NSIS is a 32-bit executable, so its registry entries are usually redirected.
  foreach ($key in @("HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VoiletXterm", "HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\VoiletXterm")) {
    $value = (Get-ItemProperty $key -ErrorAction SilentlyContinue).UninstallString
    if ($value) { return $value.Trim([char]34) }
  }
  $fallback = Join-Path (Join-Path $env:ProgramFiles "VoiletXterm") "uninstall.exe"
  if (Test-Path $fallback) { return $fallback }
  return $null
}

$proc = $null
$un = $null
$uninst = $null
try {
  $proc = Start-Process -FilePath (Resolve-Path $Installer).Path -PassThru
  $h = [IntPtr]::Zero
  for ($k=0; $k -lt 60 -and $h -eq [IntPtr]::Zero; $k++) {
    Start-Sleep -Milliseconds 500
    $h = [VxInstaller]::Main([uint32[]]@([uint32]$proc.Id))
  }
  if ($h -eq [IntPtr]::Zero) { throw "Installer window not found" }
  Start-Sleep -Seconds 1
  Show-Controls $h "welcome"
  Capture-Installer $h "windows-installer-welcome"

  Click-Next $h
  Start-Sleep -Seconds 2
  Show-Controls $h "directory"

  Click-Next $h
  $finish = $null
  for ($k=0; $k -lt 60; $k++) {
    Start-Sleep -Milliseconds 500
    $candidates = @([VxInstaller]::Children($h) | Where-Object { $_.Class -eq "Button" -and $_.Text -like "*VoiletXterm*" })
    if ($candidates.Count -gt 0) { $finish = $candidates[0]; break }
  }
  Show-Controls $h "finish"
  Capture-Installer $h "windows-installer-finish"
  if ($null -eq $finish) { throw "Installer finish page was not reached" }
  if ($finish.Text -ne $expected) {
    throw "Installer finish checkbox text mismatch: '$($finish.Text)', expected '$expected'"
  }
  Write-Output "OK: installer finish checkbox displays $expected"

  $uninst = Get-Uninstaller
  Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
  $proc = $null

  if ($uninst) {
    $uninst = $uninst.Trim('"')
    $un = Start-Process -FilePath $uninst -PassThru
    $uh = [IntPtr]::Zero
    for ($k=0; $k -lt 40 -and $uh -eq [IntPtr]::Zero; $k++) {
      Start-Sleep -Milliseconds 500
      # NSIS uninstallers relaunch themselves from a temporary directory.
      $allPids = [uint32[]]@(Get-Process | ForEach-Object { [uint32]$_.Id })
      $candidate = [VxInstaller]::FindTitled($allPids, "VoiletXterm")
      if ($candidate -ne [IntPtr]::Zero) { $uh = $candidate }
    }
    if ($uh -eq [IntPtr]::Zero) { throw "Uninstaller window not found" }
    Show-Controls $uh "uninstall"
    Capture-Installer $uh "windows-uninstaller-confirm"
  } else {
    throw "Uninstaller registry entry not found"
  }
}
finally {
  if ($proc) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
  $remaining = [VxInstaller]::FindTitled([uint32[]]@(Get-Process | ForEach-Object { [uint32]$_.Id }), "VoiletXterm")
  if ($remaining -ne [IntPtr]::Zero) {
    $owner = [uint32]0
    [void][VxInstaller]::GetWindowThreadProcessId($remaining, [ref]$owner)
    Stop-Process -Id $owner -Force -ErrorAction SilentlyContinue
  }
  if (-not $uninst) {
    $uninst = Get-Uninstaller
    if ($uninst) { $uninst = $uninst.Trim('"') }
  }
  if ($uninst -and (Test-Path $uninst)) {
    Start-Process -FilePath $uninst -ArgumentList "/S" -Wait
    Start-Sleep -Seconds 2
  }
}
