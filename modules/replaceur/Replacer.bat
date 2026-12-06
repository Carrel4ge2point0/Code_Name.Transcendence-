@echo off
chcp 65001 >nul
setlocal
rem Glisser un ou plusieurs JSON modifiés sur ce fichier : ils sont réencodés et posés dans le jeu (jeu fermé).
rem Drop one or more edited JSON files on this file: they are re-encoded and placed in the game (game closed).
call "%~dp0commun.bat" || exit /b 1
if "%~1"=="" ( echo Glisse un JSON sur Replacer.bat / Drop a JSON on Replacer.bat & pause & exit /b 1 )
"%~dp0acanim-replacer.exe" replacer "%JEU%" "%TRAVAIL%" %*
pause
