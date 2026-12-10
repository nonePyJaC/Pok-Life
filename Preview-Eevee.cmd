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
if exist "bin\pokelife.exe" goto current
if exist "bin\pokelife-a01.exe" goto binary
where cargo >nul 2>nul
if not errorlevel 1 goto source
if "%~1"=="" if exist "bin\pokelife-probe.exe" (
  "bin\pokelife-probe.exe" --preview
  goto done
)
echo Build the A01 probe with Cargo or use the Windows A01 package.
pause
exit /b 1

:binary
if "%~1"=="" (
  "bin\pokelife-a01.exe" --preview
) else (
  "bin\pokelife-a01.exe" %*
)
goto done

:current
if "%~1"=="" (
  "bin\pokelife.exe" --preview
) else (
  "bin\pokelife.exe" %*
)
goto done

:source
if "%~1"=="" (
  cargo run --quiet --release --locked -- --preview
) else (
  cargo run --quiet --release --locked -- %*
)

:done
set "probe_result=%errorlevel%"
if not "%probe_result%"=="0" pause
exit /b %probe_result%
