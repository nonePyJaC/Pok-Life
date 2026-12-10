@echo off
setlocal
cd /d "%~dp0"
if not exist "bin\pokelife.exe" goto source
"bin\pokelife.exe" --play
goto done

:source
cargo run --quiet --release --locked -- --play

:done
set "probe_result=%errorlevel%"
if not "%probe_result%"=="0" pause
exit /b %probe_result%
