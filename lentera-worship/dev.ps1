param([switch]$RebuildPlayer)

Get-Process core_player, lentera-worship -ErrorAction SilentlyContinue | Stop-Process -Force
$env:PATH = "C:\vcpkg\installed\x64-windows\bin;$env:PATH"
$root = "D:\lentera-worship\lentera-worship"
$playerExe = "$root\src-tauri\player\core_player.exe"

if ($RebuildPlayer -or -not (Test-Path $playerExe)) {
    Set-Location "$root\core_player"
    cargo build --release
    New-Item -ItemType Directory -Force "$root\src-tauri\player" | Out-Null
    Copy-Item target\release\core_player.exe $playerExe -Force
}

Remove-Item "$root\src-tauri\target\debug\player" -Recurse -Force -ErrorAction SilentlyContinue
Set-Location $root
npm run tauri dev