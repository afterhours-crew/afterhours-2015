@echo off
setlocal EnableExtensions EnableDelayedExpansion
cd /d "%~dp0"

rem Wanted local play defaults: every ordinary race open, lighter traffic.
rem Parentheses in Program Files (x86) need delayed expansion inside if blocks.
set "GAME_DIR=C:\Program Files (x86)\Steam\steamapps\common\Need for Speed"
set "CARGO_TARGET_DIR=%CD%\target"
set "LAUNCHER=%CARGO_TARGET_DIR%\release\nfs-afterhours.exe"
set "SERVER=%CARGO_TARGET_DIR%\release\nfs-server.exe"

if not exist "!LAUNCHER!" (
  echo Missing !LAUNCHER!
  echo Run build.bat first.
  exit /b 1
)
if not exist "!SERVER!" (
  echo Missing !SERVER!
  echo Run build.bat first.
  exit /b 1
)
if not exist "!GAME_DIR!\NFS16.exe" (
  echo Game not found at:
  echo   !GAME_DIR!
  echo Edit GAME_DIR at the top of start.bat if your install is elsewhere.
  exit /b 1
)

echo.
echo Saving play settings: open events on, 50%% traffic, original rivals...
"!LAUNCHER!" settings --open-events on --traffic 50
if errorlevel 1 exit /b 1

echo.
echo Starting Afterhours with those settings...
echo Quit the game normally to stop the server.
echo.
"!LAUNCHER!" start --game-dir "!GAME_DIR!" --server "!SERVER!" --open-events on --traffic 50
exit /b %ERRORLEVEL%
