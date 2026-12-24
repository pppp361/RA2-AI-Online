@echo off
setlocal
chcp 65001 >nul
set "game=%~dp0..\..\dist\RA2-AI-Online-1.0-windows-x64\RA2 AI Online.exe"
if not exist "%game%" (
    echo No default player build found. See README.md.
    pause
    exit /b 1
)
start "" "%game%"
