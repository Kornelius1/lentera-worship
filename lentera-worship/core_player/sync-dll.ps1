$src = "D:\lentera-worship\lentera-worship\src-tauri\player\*.dll"
foreach ($p in "debug","release") {
    $dst = "D:\lentera-worship\lentera-worship\core_player\target\$p"
    if (Test-Path $dst) { Copy-Item $src $dst -Force }
} 
