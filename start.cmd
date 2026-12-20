@echo off
cd /d "%~dp0"
if exist ".tools\cargo\bin\cargo.exe" (
 set "CARGO_HOME=%~dp0.tools\cargo"
 set "RUSTUP_HOME=%~dp0.tools\rustup"
 set "PATH=%~dp0.tools\cargo\bin;%PATH%"
)
if not exist "target\debug\libmpv-2.dll" (
 powershell.exe -NoProfile -File "%~dp0prepare-player.ps1"
 if errorlevel 1 exit /b 1
)
cargo run --locked
if errorlevel 1 pause


