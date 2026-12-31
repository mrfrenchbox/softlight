<#
.SYNOPSIS
Tries packaging\windows\installer-softlight.cmd for real, in a made-up user
profile.

.DESCRIPTION
The installer runs with USERPROFILE, APPDATA and LOCALAPPDATA pointing into a
temporary folder: the real desktop, Start menu and installed softlight are
never touched. softlight.exe is an empty file here and every question is
answered "N", so no window opens. Stops at the first check that fails.

If softlight is open on this computer the installer waits for it to be
closed, as it should: close it before running this test.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File packaging\windows\Test-Installer.ps1
#>
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3

# A folder name with what breaks batch files: spaces, "(1)", "&", "'", "%"
# and an accent (written by its code: PowerShell 5.1 misreads it otherwise).
$Root = Join-Path ([System.IO.Path]::GetTempPath()) "softlight essai (1) & l'$([char]0xE9)t$([char]0xE9) 100% $PID"
$Unzipped = Join-Path $Root 'Windows'
$UserProfile = Join-Path $Root 'profil'
$Installed = Join-Path $UserProfile 'AppData\Local\Programs\softlight'
$Links = (Join-Path $UserProfile 'Desktop\softlight.lnk'),
         (Join-Path $UserProfile 'AppData\Roaming\Microsoft\Windows\Start Menu\Programs\softlight.lnk')
$running = $null

function Assert-That([bool]$Ok, [string]$What) {
    if (-not $Ok) { throw "ECHEC : $What" }
    "ok : $What"
}

function Set-FileText([string]$Path, [string]$Text) {
    New-Item -ItemType Directory -Force (Split-Path $Path) | Out-Null
    [System.IO.File]::WriteAllText($Path, $Text)
}

# Runs the installer in the made-up profile; gives back its exit code.
function Invoke-Installer {
    $saved = $env:USERPROFILE, $env:APPDATA, $env:LOCALAPPDATA
    try {
        $env:USERPROFILE = $UserProfile
        $env:APPDATA = Join-Path $UserProfile 'AppData\Roaming'
        $env:LOCALAPPDATA = Join-Path $UserProfile 'AppData\Local'
        # Plenty of "N": each time it finds softlight open, the installer
        # takes one as its key press.
        @('N') * 2000 | & (Join-Path $Unzipped 'Installer softlight.cmd') | Out-Host
        return $LASTEXITCODE
    } finally {
        $env:USERPROFILE, $env:APPDATA, $env:LOCALAPPDATA = $saved
    }
}

try {
    foreach ($link in $Links) { New-Item -ItemType Directory -Force (Split-Path $link) | Out-Null }
    New-Item -ItemType Directory -Force $Unzipped | Out-Null
    Copy-Item (Join-Path $PSScriptRoot 'installer-softlight.cmd') (Join-Path $Unzipped 'Installer softlight.cmd')

    Assert-That ((Invoke-Installer) -eq 1) 'sans le dossier softlight a cote (zip pas extrait) : refuse'
    Assert-That (-not (Test-Path $Installed)) 'et rien n''est installe'

    Set-FileText (Join-Path $Unzipped 'softlight\softlight.exe') 'version 1'
    Set-FileText (Join-Path $Unzipped 'softlight\demo\Mire animee.mp4') 'video'
    Set-FileText (Join-Path $Unzipped 'softlight\materiaux\vague.fs') 'livre'
    Set-Content -LiteralPath (Join-Path $Unzipped 'softlight\softlight.exe') -Stream Zone.Identifier "[ZoneTransfer]`r`nZoneId=3"
    Assert-That ((Invoke-Installer) -eq 0) 'premiere installation'
    Assert-That ((Get-Content -Raw (Join-Path $Installed 'softlight.exe')) -eq 'version 1') 'le programme est copie'
    Assert-That (Test-Path (Join-Path $Installed 'demo\Mire animee.mp4')) 'la demo est copiee'
    Assert-That (Test-Path (Join-Path $Installed 'materiaux\vague.fs')) 'les materiaux sont copies'
    Assert-That (-not (Get-Item (Join-Path $Installed 'softlight.exe') -Stream Zone.Identifier -ErrorAction SilentlyContinue)) 'le programme n''est plus marque "vient d''Internet"'
    foreach ($link in $Links) {
        $target = (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath
        Assert-That ($target -eq (Join-Path $Installed 'softlight.exe')) "raccourci : $(Split-Path -Leaf (Split-Path $link))"
    }

    Set-FileText (Join-Path $Installed 'materiaux\vague.fs') 'modifie par l''utilisateur'
    Set-FileText (Join-Path $Installed 'materiaux\a moi.fs') 'a moi'
    Set-FileText (Join-Path $Installed 'projecteurs\a moi.gdtf') 'a moi'
    Set-FileText (Join-Path $Installed 'ffmpeg.exe') 'pose a la main'
    Set-FileText (Join-Path $Unzipped 'softlight\softlight.exe') 'version 2 !'
    Set-FileText (Join-Path $Unzipped 'softlight\materiaux\nouveau.fs') 'livre'
    # Another program under softlight's name: the installer must wait for its
    # end, never stop it (a show may be running).
    $open = Join-Path $Root 'softlight.exe'
    Copy-Item "$env:SystemRoot\System32\ping.exe" $open
    $running = Start-Process $open '-n 4 127.0.0.1' -WindowStyle Hidden -PassThru
    Assert-That ((Invoke-Installer) -eq 0) 'mise a jour'
    Assert-That ($running.HasExited -and $running.ExitCode -eq 0) 'softlight ouvert : attendu jusqu''a sa fin, pas arrete'
    Assert-That ((Get-Content -Raw (Join-Path $Installed 'softlight.exe')) -eq 'version 2 !') 'le programme est remplace'
    Assert-That ((Get-Content -Raw (Join-Path $Installed 'materiaux\vague.fs')) -like 'modifie*') 'un materiau modifie est garde'
    Assert-That (Test-Path (Join-Path $Installed 'materiaux\a moi.fs')) 'un materiau ajoute est garde'
    Assert-That (Test-Path (Join-Path $Installed 'materiaux\nouveau.fs')) 'un nouveau materiau est ajoute'
    Assert-That (Test-Path (Join-Path $Installed 'projecteurs\a moi.gdtf')) 'une fiche de projecteur ajoutee est gardee'
    Assert-That (Test-Path (Join-Path $Installed 'ffmpeg.exe')) 'ffmpeg.exe pose a la main est garde'
    'tout est bon'
} finally {
    if ($running) { $running.WaitForExit() }
    if (Test-Path -LiteralPath $Root) { Remove-Item -LiteralPath $Root -Recurse -Force -Confirm:$false }
}
