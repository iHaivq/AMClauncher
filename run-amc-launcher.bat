@echo off
setlocal
set "ROOT=%~dp0"
if exist "%ROOT%dist\AMC Launcher.exe" (
    start "" "%ROOT%dist\AMC Launcher.exe" %*
    exit /b 0
)
if exist "%ROOT%target\release\oneclient_app.exe" (
    start "" "%ROOT%target\release\oneclient_app.exe" %*
    exit /b 0
)
if exist "%ROOT%target\debug\oneclient_app.exe" (
    start "" "%ROOT%target\debug\oneclient_app.exe" %*
    exit /b 0
)
echo AMC Launcher executable not found. Run build-amc-launcher.ps1 -Release first.
pause
exit /b 1
