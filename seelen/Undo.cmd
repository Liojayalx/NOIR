@echo off
if not exist "%~dp0install.ps1" (echo Please extract the whole ZIP file first, then run this again.) else powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" -Undo
pause
