Get-Process core_player, lentera-worship -ErrorAction SilentlyContinue | Stop-Process -Force
$env:PATH = "C:\vcpkg\installed\x64-windows\bin;$env:PATH"
$root = "D:\lentera-worship\lentera-worship"

Set-Location "$root\core_player"
cargo build --release
Copy-Item target\release\core_player.exe "$root\src-tauri\player\core_player.exe" -Force
Remove-Item "$root\src-tauri\target\release\player" -Recurse -Force -ErrorAction SilentlyContinue

Set-Location $root
npm run tauri build