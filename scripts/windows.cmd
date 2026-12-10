@echo off
rem Runs scripts\windows.ps1 without being blocked by ExecutionPolicy.
rem Usage: scripts\windows.cmd [run^|dev^|build^|publish^|test^|clean] [-Arch x64^|arm64]
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0windows.ps1" %*
exit /b %ERRORLEVEL%
