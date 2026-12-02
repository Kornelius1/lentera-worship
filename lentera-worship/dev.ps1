Get-Process core_player -ErrorAction SilentlyContinue | Stop-Process -Force
Set-Location "D:\lentera-worship\lentera-worship\core_player"
$env:PATH = "C:\vcpkg\installed\x64-windows\bin;$env:PATH"
cargo build --release
Set-Location ..
npm run tauri dev
