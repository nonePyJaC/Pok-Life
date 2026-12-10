@echo off
setlocal
cd /d "%~dp0"
if not exist "private_assets\idle.bgra" (
  echo Prepare the local Eevee assets first:
  echo   python -m pip install Pillow
  echo   python tools\prepare_eevee.py
  pause
  exit /b 1
)
"bin\pokelife-probe.exe" --preview
if errorlevel 1 pause
