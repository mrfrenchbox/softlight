#!/bin/bash
# Installe softlight sur ce PC Linux, pour ce compte seulement.
#
# Pose le dossier « softlight » (à côté de ce fichier) dans
# ~/.local/Programs/softlight, avec un lanceur dans le menu des
# applications et la commande « softlight ». Relancé avec une version plus
# récente, il met à jour ; tes dossiers « materiaux » et « projecteurs » ne
# sont pas touchés.
#
# Seul l'accès aux boîtiers USB (Sunlite, lasers) demande le mot de passe administrateur
# (une règle dans /etc/udev/rules.d), et seulement si on répond oui.

set -Eeuo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
SOURCE="$HERE/softlight"
TARGET="$HOME/.local/Programs/softlight"
BIN="$HOME/.local/bin/softlight"
DESKTOP="$HOME/.local/share/applications/softlight.desktop"
RULE=/etc/udev/rules.d/70-softlight.rules
OLD_RULE=/etc/udev/rules.d/99-softlight.rules

trap 'echo; echo "ÉCHEC : une commande a échoué (ligne $LINENO)."; exit 1' ERR

if [ ! -x "$SOURCE/softlight" ]; then
    echo "ÉCHEC : le dossier « softlight » est introuvable à côté de ce fichier."
    exit 1
fi

echo "Installation de softlight dans $TARGET"
mkdir -p "$TARGET" "$(dirname "$BIN")" "$(dirname "$DESKTOP")"
# Remplacé, jamais réécrit sur place : une version ouverte continue.
cp -r --remove-destination "$SOURCE/." "$TARGET/"
ln -sfn "$TARGET/softlight" "$BIN"

cat > "$DESKTOP" <<ENTRY
[Desktop Entry]
Type=Application
Name=softlight
GenericName=Régie lumière et vidéo
Comment=Lumière DMX, pixel mapping, vidéo projetée
Exec="$TARGET/softlight"
Icon=applications-multimedia
Terminal=false
Categories=AudioVideo;
ENTRY

if ! command -v ffmpeg >/dev/null 2>&1; then
    echo
    echo "ffmpeg manque : seules les vidéos HAP seront lues. Pour l'ajouter :"
    echo "  Arch, CachyOS : sudo pacman -S ffmpeg      Debian, Ubuntu : sudo apt install ffmpeg"
fi

# Une règle d'avant ne connaît pas les boîtiers laser : la proposer encore.
if ! cmp -s "$TARGET/70-softlight.rules" "$RULE" && [ -t 0 ]; then
    echo
    read -r -p "As-tu un boîtier Sunlite SIUDI-DMX OUT, ou un boîtier laser Helios ou LaserCube en USB ? Autoriser son accès demande ton mot de passe. [o/N] " answer
    if [[ "$answer" == [oOyY]* ]]; then
        sudo install -m 644 "$TARGET/70-softlight.rules" "$RULE"
        # L'ancien nom passait trop tard : sans effet.
        sudo rm -f "$OLD_RULE"
        sudo udevadm control --reload
        echo "Fait. Débranche puis rebranche le boîtier."
    fi
fi

echo
echo "softlight est installé : cherche « softlight » dans le menu des applications."
