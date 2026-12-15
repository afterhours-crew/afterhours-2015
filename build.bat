@echo off
setlocal EnableExtensions
cd /d "%~dp0"

rem Always build into this checkout's target\, not a sandbox cache.
set "CARGO_TARGET_DIR=%CD%\target"
set "CARGO_TERM_COLOR=always"

echo.
echo === Afterhours 2015 release build ===
echo Target: %CARGO_TARGET_DIR%
echo.

where cargo >nul 2>&1
if errorlevel 1 (
  echo cargo was not found on PATH. Install Rust from https://rustup.rs/
  exit /b 1
)

cargo build --release -p nfs-server -p nfs-afterhours -p nfs-save-edit --locked
if errorlevel 1 (
  echo.
  echo Build failed.
  exit /b 1
)

echo.
echo Built:
echo   %CARGO_TARGET_DIR%\release\nfs-server.exe
echo   %CARGO_TARGET_DIR%\release\nfs-afterhours.exe
echo   %CARGO_TARGET_DIR%\release\nfs-save-edit.exe
echo.
echo Next: run start.bat to play with open events, or save-edit.bat to edit a save.
exit /b 0
