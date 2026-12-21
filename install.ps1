# Pasang rilis ke Cargo bin. Pakai -Daemon untuk jalan saat login.
param([switch]$Daemon)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$dir = Join-Path $cargoHome 'bin'
cargo install --path . --force
if ($LASTEXITCODE -ne 0) { throw 'cargo install gagal' }
$exe = Join-Path $dir 'zero.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "hasil instalasi tidak ditemukan: $exe" }
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
$localDir = Join-Path $env:LOCALAPPDATA 'zero'
$entries = @($path -split ';' | Where-Object {
  $_ -and $_.TrimEnd('\') -ne $dir.TrimEnd('\') -and $_.TrimEnd('\') -ne $localDir.TrimEnd('\')
})
$newPath = (@($dir) + $entries) -join ';'
if ($newPath -ne $path) {
  [Environment]::SetEnvironmentVariable('Path', $newPath, 'User')
  Write-Host "Cargo bin diprioritaskan di PATH. Buka terminal baru, atau restart VS Code."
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
Write-Host "Selesai: $exe"
