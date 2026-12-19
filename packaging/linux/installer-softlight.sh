#!/bin/bash
# Installe softlight sur ce PC Linux (CachyOS, Arch, etc.).
#
# Pose le dossier "softlight" (à côté de ce fichier) dans
# ~/.local/Programs/softlight, crée un lanceur d'applications et un lien
# sur le bureau. Pas besoin d'être administrateur.
#
# ffmpeg est utilisé pour les vidéos H.264 / ProRes (le HAP n'en a pas
# besoin). Il est installé si possible, sinon softlight marche quand même.

set -Eeuo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
SOURCE="$HERE/softlight"
TARGET="$HOME/.local/Programs/softlight"
BIN="$HOME/.local/bin/softlight"
DESKTOP="$HOME/.local/share/applications/softlight.desktop"
ICON="$TARGET/softlight.png"

finish() {
    echo
    read -r -p "Appuie sur Entrée pour fermer cette fenêtre. " _ || true
}

fail() {
    echo
    echo "ÉCHEC : $1"
    finish
    exit 1
}

trap 'fail "une commande a échoué (ligne $LINENO)."' ERR

echo "Installation de softlight"

# 1. Vérifier que le dossier source est là
[ -x "$SOURCE/softlight" ] || fail "le dossier 'softlight' (avec softlight à l'intérieur) est introuvable à côté de ce fichier."

# 2. Copier le programme
mkdir -p "$TARGET"
cp -r "$SOURCE/"* "$TARGET/"
chmod +x "$TARGET/softlight" "$TARGET/sl-test" 2>/dev/null || true

# 3. Lien dans ~/.local/bin
mkdir -p "$HOME/.local/bin"
ln -sf "$TARGET/softlight" "$BIN"

# 4. Lanceur d'applications
cat > "$DESKTOP" << DESKTOP
[Desktop Entry]
Name=softlight
GenericName=Régie lumière et pixel mapping
Comment=Logiciel de régie : lumière DMX, pixel mapping, vidéo projetée
Exec=$BIN %F
Icon=softlight
Terminal=false
Type=Application
Categories=AudioVideo;Audio;
MimeType=application/x-softlight;
Desktop Entry
DESKTOP

# 5. Icône (si fournie)
if [ -f "$SOURCE/softlight.png" ]; then
    cp "$SOURCE/softlight.png" "$ICON"
fi

# 6. ffmpeg (optionnel)
if command -v ffmpeg >/dev/null 2>&1; then
    echo "ffmpeg déjà présent : $(command -v ffmpeg)"
else
    echo "ffmpeg manque : softlight marche, mais ne lit que les vidéos HAP."
    echo "Pour ajouter ffmpeg plus tard : sudo pacman -S ffmpeg (CachyOS/Arch)"
fi

echo
echo "softlight est installé : $TARGET"
echo "Lanceur : $BIN (dans ton PATH)"
echo "Menu d'applications : softlight (catégorie AudioVidéo)"
echo "Dossier des matériaux : ~/coffre/materiaux (ou celui de ton choix)"

finish
