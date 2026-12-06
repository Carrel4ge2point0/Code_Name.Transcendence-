@echo off
chcp 65001 >nul
setlocal
rem Remet le jeu comme avant le premier replacement (jeu fermé). / Restores the game as before the first replacement.
call "%~dp0commun.bat" || exit /b 1
"%~dp0acanim-replacer.exe" retablir "%JEU%" "%TRAVAIL%"
pause
