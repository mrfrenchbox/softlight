<#
.SYNOPSIS
Builds a softlight release zip from the current commit.

.DESCRIPTION
Kind Windows: release\softlight-portable-windows-<date>.zip, the portable
folder (softlight.exe, sl-test.exe, sl-mcp.exe, demo, packs, materiaux, gdtf, mode-d-emploi.md,
LISEZ-MOI.txt, LICENSE.txt, THIRD_PARTY.md) and beside it the installer that copies it on a PC
(packaging\windows\installer-softlight.cmd).

Kind UsbKey: release\softlight-cle-usb-<date>.zip, a top folder holding the
same two in Windows, a Mac folder (the installer packaging\macos\
installer-softlight.command, the sources of HEAD from git archive and
LISEZ-MOI-Mac.txt) and a top LISEZ-MOI.txt.

softlight's own materials and effects are inside the program. The user's
(materiaux\*.fs, not in git) go in both folders, read from the main checkout
even when this script runs in a worktree.

The Windows programs are built with a static C runtime (no Visual C++
redistributable needed on the target PC) into target-portable\, kept apart
from target\ so normal builds are not redone. The GDTF files are zipped from
the folders of gdtf-a-tester\ (each folder holds a description.xml; its name
with "_" read as a space gives the file name). Entry names use "/", so every
unzip tool (Archive Utility on the Mac included) sees the folders; the Mac
installer entry is marked as a Unix file with mode 755, so a double-click
runs it.

The working tree must be clean, so the zip matches a commit (-AllowDirty to
build anyway). An existing zip is never overwritten. Writes only into
target-portable\ and release\.

.EXAMPLE
powershell -ExecutionPolicy Bypass -File packaging\New-ReleaseZip.ps1 -Kind UsbKey

.EXAMPLE
powershell -ExecutionPolicy Bypass -File packaging\New-ReleaseZip.ps1 -Kind Windows -NoBuild
#>
[CmdletBinding()]
param(
    [ValidateSet('Windows', 'UsbKey')][string]$Kind = 'UsbKey',
    [string]$Date = (Get-Date -Format 'yyyy-MM-dd'),
    [switch]$NoBuild,
    [switch]$AllowDirty
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3

$Project = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$Packaging = $PSScriptRoot
$TargetDir = Join-Path $Project 'target-portable'
$Built = Join-Path $TargetDir 'release'
$Release = Join-Path $Project 'release'
# The .git folder all worktrees share sits in the main checkout, where the
# user runs softlight and so keeps their materials.
$UserMaterials = Join-Path (Split-Path (& git -C $Project rev-parse --path-format=absolute --git-common-dir)) 'materiaux'
$Utf8 = New-Object System.Text.UTF8Encoding($false)
# Unix "regular file, rwxr-xr-x" in the high 16 bits of a zip entry's
# external attributes (0x81ED0000; written in decimal because PowerShell
# reads 0x81ED0000 as a negative Int32).
$UnixExecutable = [uint32]2179792896

# Stops when the working tree has changes, unless -AllowDirty.
function Assert-CleanTree {
    $changes = & git -C $Project status --porcelain
    if ($LASTEXITCODE -ne 0) { throw "git status a echoue" }
    if ($changes -and -not $AllowDirty) {
        throw "le dossier a des changements non enregistres dans git (git status) ; enregistre-les, ou relance avec -AllowDirty"
    }
}

# The short id of HEAD, written in the LISEZ-MOI files.
function Get-ShortCommit {
    $id = & git -C $Project rev-parse --short HEAD
    if ($LASTEXITCODE -ne 0) { throw "git rev-parse a echoue" }
    return $id.Trim()
}

# Builds softlight.exe, sl-test.exe and sl-mcp.exe with a static C runtime and without
# the user's account name in the source paths they carry, then gives back
# CARGO_ENCODED_RUSTFLAGS (its separator allows spaces in paths) and
# CARGO_TARGET_DIR as they were.
function Invoke-PortableBuild {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
    }
    $savedFlags = $env:CARGO_ENCODED_RUSTFLAGS
    $savedTarget = $env:CARGO_TARGET_DIR
    try {
        $env:CARGO_ENCODED_RUSTFLAGS = "-Ctarget-feature=+crt-static", "--remap-path-prefix=$env:USERPROFILE=~" -join [char]0x1f
        $env:CARGO_TARGET_DIR = $TargetDir
        & cargo build --release --manifest-path (Join-Path $Project 'Cargo.toml') -p softlight -p sl-test -p sl-mcp
        if ($LASTEXITCODE -ne 0) { throw "cargo build a echoue (code $LASTEXITCODE)" }
    } finally {
        $env:CARGO_ENCODED_RUSTFLAGS = $savedFlags
        $env:CARGO_TARGET_DIR = $savedTarget
    }
}

# Copies a text template, with {{DATE}} and {{COMMIT}} filled in.
function Write-FilledTemplate([string]$From, [string]$To, [string]$Commit) {
    $text = [System.IO.File]::ReadAllText($From, $Utf8)
    $text = $text.Replace('{{DATE}}', $Date).Replace('{{COMMIT}}', $Commit)
    [System.IO.File]::WriteAllText($To, $text, $Utf8)
}

# Adds every file under $Folder to $Archive, under $Prefix, with "/" in
# entry names; an empty folder gets an entry of its own.
function Add-FolderToZip($Archive, [string]$Folder, [string]$Prefix) {
    $root = (Resolve-Path $Folder).Path
    foreach ($item in Get-ChildItem $root -Recurse -Force) {
        $inside = $item.FullName.Substring($root.Length).TrimStart('\').Replace('\', '/')
        $name = if ($Prefix) { "$Prefix/$inside" } else { $inside }
        if ($item.PSIsContainer) {
            if (-not (Get-ChildItem $item.FullName -Force)) { [void]$Archive.CreateEntry("$name/") }
        } else {
            [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($Archive, $item.FullName, $name, 'Optimal')
        }
    }
}

# Zips $Folder into a new zip at $Zip (refused if it exists).
function New-ZipFromFolder([string]$Folder, [string]$Zip, [string]$Prefix) {
    if (Test-Path $Zip) { throw "le zip existe deja : $Zip" }
    $archive = [System.IO.Compression.ZipFile]::Open($Zip, 'Create')
    try { Add-FolderToZip $archive $Folder $Prefix } finally { $archive.Dispose() }
}

# One .gdtf per folder of gdtf-a-tester that holds a description.xml.
function Copy-GdtfFiles([string]$Into) {
    $source = Join-Path $Project 'gdtf-a-tester'
    foreach ($folder in Get-ChildItem $source -Directory) {
        if (-not (Test-Path (Join-Path $folder.FullName 'description.xml'))) { continue }
        $name = $folder.Name.Replace('_', ' ') + '.gdtf'
        New-ZipFromFolder $folder.FullName (Join-Path $Into $name) ''
    }
}

# The user's own materials and effects: the files softlight reads there.
function Copy-Materials([string]$Into) {
    New-Item -ItemType Directory -Force $Into | Out-Null
    Get-ChildItem $UserMaterials -Filter '*.fs' -File | Copy-Item -Destination $Into
}

# The portable Windows folder, ready to zip, and its installer beside it.
function Copy-WindowsFolder([string]$Into, [string]$Commit) {
    New-Item -ItemType Directory -Force $Into, (Join-Path $Into 'gdtf') | Out-Null
    Copy-Materials (Join-Path $Into 'materiaux')
    foreach ($exe in 'softlight.exe', 'sl-test.exe', 'sl-mcp.exe') {
        $path = Join-Path $Built $exe
        if (-not (Test-Path $path)) { throw "programme introuvable : $path (relance sans -NoBuild)" }
        Copy-Item $path $Into
    }
    Write-FilledTemplate (Join-Path $Packaging 'windows\LISEZ-MOI.txt') (Join-Path $Into 'LISEZ-MOI.txt') $Commit
    Copy-Item (Join-Path $Project 'docs\softlight.md') (Join-Path $Into 'mode-d-emploi.md')
    # The GPL asks for its text beside the program; .txt so a double-click opens it.
    Copy-Item (Join-Path $Project 'LICENSE') (Join-Path $Into 'LICENSE.txt')
    Copy-Item (Join-Path $Project 'THIRD_PARTY.md') $Into
    Copy-GdtfFiles (Join-Path $Into 'gdtf')
    Copy-Item -Recurse (Join-Path $Project 'apps\softlight\demo') (Join-Path $Into 'demo')
    Copy-Item -Recurse (Join-Path $Project 'packs') (Join-Path $Into 'packs')
    Copy-Item (Join-Path $Packaging 'windows\installer-softlight.cmd') (Join-Path (Split-Path $Into) 'Installer softlight.cmd')
}

# The Mac folder: installer, sources of HEAD, the user's materials, LISEZ-MOI.
function Copy-MacFolder([string]$Into, [string]$Commit) {
    New-Item -ItemType Directory -Force $Into | Out-Null
    Copy-Materials (Join-Path $Into 'materiaux')
    Copy-Item (Join-Path $Packaging 'macos\installer-softlight.command') (Join-Path $Into 'Installer softlight.command')
    Write-FilledTemplate (Join-Path $Packaging 'macos\LISEZ-MOI-Mac.txt') (Join-Path $Into 'LISEZ-MOI-Mac.txt') $Commit
    & git -C $Project archive --format=zip -o (Join-Path $Into 'sources-softlight.zip') HEAD
    if ($LASTEXITCODE -ne 0) { throw "git archive a echoue" }
}

# Marks each central-directory entry whose name ends in ".command" as made
# on Unix (high byte of "version made by" = 3) with mode rwxr-xr-x.
function Set-CommandEntriesExecutable([string]$Zip) {
    $bytes = [System.IO.File]::ReadAllBytes($Zip)
    $end = -1
    for ($i = $bytes.Length - 22; $i -ge 0; $i--) {
        if ([BitConverter]::ToUInt32($bytes, $i) -eq 0x06054b50) { $end = $i; break }
    }
    if ($end -lt 0) { throw "fin du zip introuvable" }
    $count = [BitConverter]::ToUInt16($bytes, $end + 10)
    $at = [int][BitConverter]::ToUInt32($bytes, $end + 16)
    $marked = 0
    for ($n = 0; $n -lt $count; $n++) {
        if ([BitConverter]::ToUInt32($bytes, $at) -ne 0x02014b50) { throw "entree $n du zip illisible" }
        $nameLength = [BitConverter]::ToUInt16($bytes, $at + 28)
        $extraLength = [BitConverter]::ToUInt16($bytes, $at + 30)
        $commentLength = [BitConverter]::ToUInt16($bytes, $at + 32)
        $name = [System.Text.Encoding]::UTF8.GetString($bytes, $at + 46, $nameLength)
        if ($name.EndsWith('.command')) {
            $bytes[$at + 5] = 3
            [BitConverter]::GetBytes($UnixExecutable).CopyTo($bytes, $at + 38)
            $marked++
        }
        $at += 46 + $nameLength + $extraLength + $commentLength
    }
    if ($marked -ne 1) { throw "installateur Mac marque $marked fois au lieu d'une" }
    [System.IO.File]::WriteAllBytes($Zip, $bytes)
}

Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
Assert-CleanTree
$commit = Get-ShortCommit
if (-not $NoBuild) { Invoke-PortableBuild }

$stage = Join-Path $Release "staging-$Kind-$Date"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage -Confirm:$false }
if ($Kind -eq 'Windows') {
    $zip = Join-Path $Release "softlight-portable-windows-$Date.zip"
    if (Test-Path $zip) { throw "le zip existe deja : $zip" }
    Copy-WindowsFolder (Join-Path $stage 'softlight') $commit
    New-ZipFromFolder $stage $zip ''
} else {
    $zip = Join-Path $Release "softlight-cle-usb-$Date.zip"
    if (Test-Path $zip) { throw "le zip existe deja : $zip" }
    $top = Join-Path $stage "softlight-$Date"
    New-Item -ItemType Directory -Force $top | Out-Null
    Write-FilledTemplate (Join-Path $Packaging 'LISEZ-MOI-cle.txt') (Join-Path $top 'LISEZ-MOI.txt') $commit
    Copy-WindowsFolder (Join-Path $top 'Windows\softlight') $commit
    Copy-MacFolder (Join-Path $top 'Mac') $commit
    New-ZipFromFolder $stage $zip ''
    Set-CommandEntriesExecutable $zip
}
Remove-Item -Recurse -Force $stage -Confirm:$false
"zip : $zip ({0:N0} octets), version $commit" -f (Get-Item $zip).Length
