@echo off
chcp 65001 >nul
setlocal
rem Extrait des animations de Mirage en JSON (dans le dossier de travail\animations).
rem Extracts Mirage animations as JSON (into work folder\animations).
call "%~dp0commun.bat" || exit /b 1
if not exist "%TRAVAIL%\index.tsv" (
  echo Première fois : liste des animations du jeu ^(1 à 2 minutes^)... / First run: listing the game's animations...
  "%~dp0acanim-extraire.exe" indexer "%JEU%" "%TRAVAIL%" || ( pause & exit /b 1 )
  "%~dp0acanim-extraire.exe" squelette "%JEU%" "%TRAVAIL%" || ( pause & exit /b 1 )
)
:boucle
echo.
set "MOT="
set /p "MOT=Mot à chercher (vide pour quitter) / Word to search (empty to quit) : "
if not defined MOT exit /b 0
"%~dp0acanim-extraire.exe" chercher "%TRAVAIL%" "%MOT%"
set "NOM="
set /p "NOM=Nom exact à extraire (vide pour chercher encore) / Exact name to extract : "
if not defined NOM goto boucle
"%~dp0acanim-extraire.exe" extraire "%JEU%" "%TRAVAIL%" %NOM%
echo JSON : "%TRAVAIL%\animations"
goto boucle
