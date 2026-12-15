@echo off
rem Pack the notes made with I into one zip file and show it, ready to send.
setlocal
set "N="
if exist "%OneDrive%\Desktop\7m-notes\" set "N=%OneDrive%\Desktop\7m-notes"
if not defined N if exist "%USERPROFILE%\Desktop\7m-notes\" set "N=%USERPROFILE%\Desktop\7m-notes"
if not defined N if exist "%APPDATA%\7m\7m-notes\" set "N=%APPDATA%\7m\7m-notes"
if not defined N (
  echo No notes found yet. In the game press I, click the picture, type a note,
  echo press Enter, then Esc. The game says where it saved them.
  pause
  exit /b 1
)
powershell -NoProfile -Command "Compress-Archive -Force -Path (Join-Path $env:N '*') -DestinationPath ($env:N + '.zip')"
if errorlevel 1 (
  echo Could not make the zip file. You can send the folder itself:
  echo %N%
  pause
  exit /b 1
)
explorer /select,"%N%.zip"
echo.
echo Your notes are in %N%.zip
echo Send that file to the person who gave you the game.
pause
