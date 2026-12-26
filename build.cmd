@echo off
setlocal
rem TokenLens one-shot release build: builds the Rust/Tauri app and copies the exe to dist\TokenLens.exe
cd /d "%~dp0src-tauri" || exit /b 1
cargo build --release || exit /b 1
if not exist "..\dist" mkdir "..\dist"
copy /y "target\release\tokenlens.exe" "..\dist\TokenLens.exe" >nul || exit /b 1
echo.
echo Built: %~dp0dist\TokenLens.exe
endlocal
