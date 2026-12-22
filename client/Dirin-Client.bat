@echo off
rem Dirin client launcher. Double click, paste the code, press Enter.
setlocal
set "HERE=%~dp0"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%HERE%Dirin-Client.ps1" %*
if errorlevel 1 (
  echo.
  echo Something went wrong. Read the messages above.
  pause
)
endlocal
