@echo off
rem Réglages partagés des lanceurs (dossier du jeu, dossier de travail), gardés dans reglages.txt à côté.
rem Shared launcher settings (game folder, work folder), kept in reglages.txt next to this file.
set "REGLAGES=%~dp0reglages.txt"
if exist "%REGLAGES%" (
  for /f "usebackq tokens=1,* delims==" %%a in ("%REGLAGES%") do set "%%a=%%b"
)
if not defined JEU set "JEU=C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games\Assassin's Creed Mirage"
if not exist "%JEU%\DataPC.forge" (
  echo Dossier du jeu introuvable / Game folder not found : "%JEU%"
  set /p "JEU=Dossier d'Assassin's Creed Mirage / Mirage folder : "
)
if not exist "%JEU%\DataPC.forge" ( echo DataPC.forge absent de "%JEU%" & pause & exit /b 1 )
if not defined TRAVAIL set "TRAVAIL=%USERPROFILE%\Documents\ACAnimations\travail"
if not exist "%TRAVAIL%" mkdir "%TRAVAIL%"
> "%REGLAGES%" echo JEU=%JEU%
>> "%REGLAGES%" echo TRAVAIL=%TRAVAIL%
exit /b 0
