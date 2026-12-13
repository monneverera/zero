# Build rilis, pasang zero.exe, tambahkan ke PATH. Pakai -Daemon untuk jalan saat login.
param([switch]$Daemon)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'build gagal' }
$dir = Join-Path $env:LOCALAPPDATA 'zero'
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item target\release\zero.exe $dir -Force
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($path -split ';') -notcontains $dir) {
  [Environment]::SetEnvironmentVariable('Path', "$path;$dir", 'User')
  Write-Host "PATH diperbarui, buka terminal baru."
}
if ($Daemon) {
  $link = Join-Path ([Environment]::GetFolderPath('Startup')) 'zero-daemon.lnk'
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
  $s.TargetPath = Join-Path $dir 'zero.exe'
  $s.Arguments = 'daemon'
  $s.WorkingDirectory = $env:USERPROFILE
  $s.WindowStyle = 7
  $s.Save()
  Write-Host "Daemon akan jalan saat login."
}
Write-Host "Selesai: $dir\zero.exe"
