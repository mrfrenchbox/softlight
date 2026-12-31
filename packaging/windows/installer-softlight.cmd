@echo off
rem Installe softlight sur ce PC, ou le met a jour : double-clic.
rem
rem Copie le dossier "softlight" pose a cote de ce fichier, pour le compte
rem Windows ouvert seulement : pas besoin d'etre administrateur.
rem
rem Dossiers utilises :
rem   %LOCALAPPDATA%\Programs\softlight             le programme
rem   %LOCALAPPDATA%\Programs\softlight\materiaux   tes materiaux ISF
rem   %LOCALAPPDATA%\Programs\softlight\projecteurs tes fiches de projecteurs
rem   bureau et menu Demarrer                       un raccourci "softlight"
rem
rem Rien n'est jamais efface, et un materiau deja la n'est pas remplace : tu
rem as pu le modifier. ffmpeg n'est installe qu'apres accord.
rem Essaye par Test-Installer.ps1. Textes sans accents : cette fenetre les
rem affiche mal sur certains PC.
setlocal
title Installation de softlight
set "SOURCE=%~dp0softlight"
set "TARGET=%LOCALAPPDATA%\Programs\softlight"
set "COPY_OPTIONS=/e /r:5 /w:1 /njh /njs /ndl /nfl /np"

echo Installation de softlight
echo.
if not exist "%SOURCE%\softlight.exe" goto no_source

:wait_closed
tasklist /fi "imagename eq softlight.exe" | findstr /i "softlight.exe" >nul
if errorlevel 1 goto copy
echo softlight est ouvert : ferme-le, puis appuie sur une touche.
pause >nul
goto wait_closed

:copy
echo === 1/3 Copie du programme
robocopy "%SOURCE%" "%TARGET%" %COPY_OPTIONS% /xd materiaux
if errorlevel 8 goto copy_failed
rem /xc /xn /xo : seulement les materiaux qui n'y sont pas encore.
if exist "%SOURCE%\materiaux" robocopy "%SOURCE%\materiaux" "%TARGET%\materiaux" %COPY_OPTIONS% /xc /xn /xo
if errorlevel 8 goto copy_failed

echo === 2/3 Raccourcis sur le bureau et dans le menu Demarrer
rem Unblock-File : sinon un zip venu d'Internet fait aussi bloquer la copie.
powershell -NoProfile -Command "$ErrorActionPreference = 'Stop'; Get-ChildItem -LiteralPath $env:TARGET -Recurse -File | Unblock-File; $shell = New-Object -ComObject WScript.Shell; foreach ($place in 'Desktop', 'Programs') { $link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath($place)) 'softlight.lnk')); $link.TargetPath = Join-Path $env:TARGET 'softlight.exe'; $link.WorkingDirectory = $env:TARGET; $link.Save() }"
if errorlevel 1 echo Les raccourcis manquent, mais softlight est bien copie.

echo === 3/3 ffmpeg (videos H.264, ProRes... ; le HAP n'en a pas besoin)
if exist "%TARGET%\ffmpeg.exe" goto installed
where ffmpeg >nul 2>nul
if not errorlevel 1 goto installed
where winget >nul 2>nul
if errorlevel 1 goto no_ffmpeg
choice /c ON /m "ffmpeg manque sur ce PC. L'installer maintenant (il faut Internet)"
if errorlevel 2 goto no_ffmpeg
winget install --exact --id Gyan.FFmpeg
if %errorlevel% equ 0 goto installed

:no_ffmpeg
echo Sans ffmpeg, softlight marche mais ne lit que les videos HAP.
echo LISEZ-MOI.txt dit comment l'ajouter plus tard.

:installed
echo.
echo softlight est installe : raccourci "softlight" sur le bureau et dans le
echo menu Demarrer.
echo Dossier : "%TARGET%"
echo.
choice /c ON /m "Ouvrir softlight maintenant"
if errorlevel 2 exit /b 0
rem Par l'Explorateur : softlight voit ainsi un ffmpeg installe a l'instant.
explorer "%TARGET%\softlight.exe"
exit /b 0

:no_source
echo ECHEC : le dossier "softlight" n'est pas a cote de ce fichier.
echo Si tu as ouvert le zip d'un double-clic, extrais-le d'abord : clic droit
echo sur le zip, "Extraire tout", puis relance ce fichier depuis le dossier
echo extrait.
goto failed

:copy_failed
echo ECHEC : la copie n'a pas abouti (la raison est ecrite au-dessus).
echo En attendant, softlight marche sans etre installe : double-clique sur
echo softlight.exe, dans le dossier "softlight" a cote de ce fichier.

:failed
echo.
pause
exit /b 1
