Get-Process core_player -ErrorAction SilentlyContinue | Stop-Process -Force
cd D:\lentera-worship\lentera-worship\core_player
$env:PATH = "C:\vcpkg\installed\x64-windows\bin;$env:PATH"
cargo build --release