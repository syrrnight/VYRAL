@echo off
setlocal
cd /d "%~dp0"
where node >nul 2>&1 || (
  echo Node.js 18 or newer is required.
  exit /b 1
)
if not exist "node_modules\" (
  call npm install
  if errorlevel 1 exit /b 1
)
call npm start
