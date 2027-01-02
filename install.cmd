@echo off
rem Cantle installer for the Windows Command Prompt (CMD).
rem
rem One-line install (paste into CMD):
rem
rem   curl -fsSL https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.cmd -o "%TEMP%\cantle-install.cmd" && "%TEMP%\cantle-install.cmd"
rem
rem This is a thin wrapper around install.ps1: it downloads the installer with
rem PowerShell (built into Windows 10/11) and runs it. The installer fetches the
rem prebuilt cantle.exe and adds it to your user PATH; no administrator rights
rem are needed. Arguments are passed through to install.ps1:
rem
rem   install.cmd -Version 0.3.0     install a specific release
rem   install.cmd -From C:\cantle    build from a local checkout
rem   install.cmd -NoModifyPath      leave PATH unchanged
rem   install.cmd -Help              show all options
setlocal
set "CANTLE_PS1_URL=https://raw.githubusercontent.com/UltraStudios-Company/cantle/main/install.ps1"
set "CANTLE_PS1=%TEMP%\cantle-install-%RANDOM%.ps1"
where powershell.exe >nul 2>nul
if errorlevel 1 (
  echo PowerShell was not found. Install PowerShell 5.1+ or download cantle-x86_64-pc-windows-gnu.zip from https://github.com/UltraStudios-Company/cantle/releases and put cantle.exe on your PATH.
  exit /b 1
)
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; try { [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072 } catch {}; Invoke-WebRequest -UseBasicParsing -Uri '%CANTLE_PS1_URL%' -OutFile '%CANTLE_PS1%'"
if errorlevel 1 (
  echo Could not download %CANTLE_PS1_URL%. Check your internet connection and try again.
  exit /b 1
)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%CANTLE_PS1%" %*
set "CANTLE_RC=%ERRORLEVEL%"
del /q "%CANTLE_PS1%" >nul 2>nul
exit /b %CANTLE_RC%
