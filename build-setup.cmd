@echo off
setlocal
rem TokenLens installer build: per-user NSIS setup (TokenLens-v1.2.0-windows-x64-setup.exe in dist\).
rem The portable exe is still built with build.cmd; this script only produces the installer.
rem Needs Tauri CLI 2.x:  cargo install tauri-cli --version "^2"  (or set TAURI_CLI_BIN to cargo-tauri.exe).
cd /d "%~dp0" || exit /b 1
set "TAURI_CMD="
if defined TAURI_CLI_BIN set "TAURI_CMD="%TAURI_CLI_BIN%" tauri"
if not defined TAURI_CMD (
  cargo tauri --version >nul 2>nul
  if not errorlevel 1 set "TAURI_CMD=cargo tauri"
)
if not defined TAURI_CMD (
  where cargo-tauri >nul 2>nul
  if not errorlevel 1 set "TAURI_CMD=cargo-tauri tauri"
)
if not defined TAURI_CMD (
  echo Tauri CLI not found. Install it once with:  cargo install tauri-cli --version "^2"
  echo or set TAURI_CLI_BIN to the full path of cargo-tauri.exe.
  exit /b 1
)
pushd src-tauri || exit /b 1
%TAURI_CMD% build --bundles nsis || (popd & exit /b 1)
popd
if not exist "dist" mkdir "dist"
set "SETUP="
for %%F in ("src-tauri\target\release\bundle\nsis\*_x64-setup.exe") do set "SETUP=%%~fF"
if not defined SETUP (
  echo Installer output not found under src-tauri\target\release\bundle\nsis
  exit /b 1
)
copy /y "%SETUP%" "dist\TokenLens-v1.2.0-windows-x64-setup.exe" >nul || exit /b 1
echo.
echo Built: %~dp0dist\TokenLens-v1.2.0-windows-x64-setup.exe
endlocal
