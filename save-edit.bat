@echo off
setlocal EnableExtensions
cd /d "%~dp0"

set "CARGO_TARGET_DIR=%CD%\target"
set "EDIT=%CARGO_TARGET_DIR%\release\nfs-save-edit.exe"

if not exist "%EDIT%" (
  echo Missing %EDIT%
  echo Run build.bat first.
  exit /b 1
)

echo.
echo Stop the game and Afterhours server before changing a save.
echo.
"%EDIT%" %*
exit /b %ERRORLEVEL%
