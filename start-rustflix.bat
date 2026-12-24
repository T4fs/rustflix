@echo off
setlocal
title Rustflix
cd /d "%~dp0"
set "TARGET=%CD%\target"

rem A machine-local .cargo\config.toml may move the build folder; ask Cargo where it is.
where cargo >nul 2>nul
if errorlevel 1 goto nocargo
for /f "usebackq delims=" %%D in (`powershell -NoProfile -Command "(cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory"`) do set "TARGET=%%D"

echo Building Rustflix. The first time takes 10 to 15 minutes.
cargo build --release
if errorlevel 1 goto failed

:run
"%TARGET%\release\rustflix.exe"
if errorlevel 1 goto failed
exit /b 0

:nocargo
if exist "%TARGET%\release\rustflix.exe" goto run
echo Rust is not installed. Get it from https://rustup.rs and start this file again.
pause
exit /b 1

:failed
echo.
echo Rustflix stopped with an error. The message above says why.
pause
exit /b 1
