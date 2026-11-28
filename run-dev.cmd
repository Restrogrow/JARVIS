@echo off
rem Handy ko source se chalao (dev mode, hot reload ke saath).
rem Double-click karo ya: run-dev.cmd
rem
rem Build output D: pe hai kyunki C: me jagah nahi thi. Isi wajah se
rem D:\rust\target\debug\resources ka junction bhi chahiye (tray icon
rem wahan se load hota hai) - wo pehle se bana hua hai.

set "VULKAN_SDK=C:\VulkanSDK\1.4.363.0"
set "CARGO_HOME=D:\rust\cargo"
set "RUSTUP_HOME=D:\rust\rustup"
set "CARGO_TARGET_DIR=D:\rust\target"
set "BUN_DIR=C:\Users\Hp\AppData\Local\Microsoft\WinGet\Packages\Oven-sh.Bun_Microsoft.Winget.Source_8wekyb3d8bbwe\bun-windows-x64"
set "PATH=%BUN_DIR%;D:\rust\cargo\bin;C:\Program Files\CMake\bin;%VULKAN_SDK%\Bin;%PATH%"

cd /d "%~dp0"
echo Handy dev server chalu kar raha hoon...
echo Rust code badloge to yahan khud rebuild hoga.
echo Band karne ke liye: is window me Ctrl+C
echo.
bun run tauri dev
pause
