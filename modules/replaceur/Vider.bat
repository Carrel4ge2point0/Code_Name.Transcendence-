@echo off
chcp 65001 >nul
setlocal
rem Retire toutes les animations remplacées (jeu fermé). / Removes all replaced animations (game closed).
call "%~dp0commun.bat" || exit /b 1
"%~dp0acanim-replacer.exe" vider "%JEU%" "%TRAVAIL%"
pause
