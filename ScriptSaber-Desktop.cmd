@echo off
setlocal
set "EXE=%~dp0target\desktop\ScriptSaber.exe"
if not exist "%EXE%" (
    echo ScriptSaber.exe was not found. Building Desktop app...
    powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0hosts\desktop\Build.ps1"
    if errorlevel 1 (
        pause
        exit /b 1
    )
)
start "" "%EXE%"
