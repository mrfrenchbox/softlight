#!/bin/bash
# Installe softlight sur ce Mac.
#
# Les sources (sources-softlight.zip, posé à côté de ce fichier) sont
# compilées sur le Mac lui-même : on ne peut pas fabriquer un programme Mac
# depuis Windows. Le résultat, « softlight », est rangé dans le dossier
# Applications de l'utilisateur (~/Applications), sans mot de passe
# administrateur.
#
# Ce qui est installé, et seulement après ta réponse :
#   - les outils d'Apple pour compiler (fenêtre d'Apple) ;
#   - Rust, l'outil qui compile softlight (rustup, depuis rust-lang.org) ;
#   - ffmpeg pour les vidéos autres que HAP (avec Homebrew, s'il est là).
# Il faut Internet la première fois. La compilation dure 5 à 15 minutes.
# Relancer ce fichier met softlight à jour (plus vite : le cache reste).
#
# Dossiers utilisés :
#   ~/softlight-compilation/sources   les sources, remplacées à chaque fois
#   ~/softlight-compilation/target    le cache de compilation (gros, gardé)
#   ~/softlight-compilation/compilation.log   le journal du dernier essai
#   ~/Applications/softlight.app      le programme
#   ~/Library/Application Support/softlight/materiaux   tes matériaux ISF
#   ~/Documents/softlight             fiches GDTF et mode d'emploi

# -E : l'arrêt sur erreur (trap ERR) vaut aussi dans les fonctions.
set -Eeuo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
SOURCES_ZIP="$HERE/sources-softlight.zip"
BUILD="$HOME/softlight-compilation"
LOG="$BUILD/compilation.log"
APP="$HOME/Applications/softlight.app"
MATERIALS="$HOME/Library/Application Support/softlight/materiaux"
DOCUMENTS="$HOME/Documents/softlight"

# Garde la fenêtre ouverte à la fin, pour lire ce qui s'est passé.
finish() {
    echo
    read -r -p "Appuie sur Entrée pour fermer cette fenêtre. " _ || true
}

fail() {
    echo
    echo "ÉCHEC : $1"
    echo "Envoie ce texte (et le fichier $LOG s'il existe) pour qu'on corrige."
    finish
    exit 1
}

trap 'fail "une commande a échoué (ligne $LINENO)."' ERR

# Pose une question oui / non ; $2 = réponse par défaut (o ou n).
ask() {
    local answer
    read -r -p "$1 " answer || answer=""
    answer="${answer:-$2}"
    case "$answer" in
        o|O|oui|Oui|OUI|y|Y) return 0 ;;
        *) return 1 ;;
    esac
}

step() {
    echo
    echo "=== $1"
}

check_sources() {
    [ -f "$SOURCES_ZIP" ] || fail "sources-softlight.zip est introuvable à côté de ce fichier ($HERE)."
    echo "Mac : $(sw_vers -productName) $(sw_vers -productVersion), processeur $(uname -m)."
}

apple_tools() {
    step "1/6 Outils d'Apple"
    if xcode-select -p >/dev/null 2>&1 && clang --version >/dev/null 2>&1; then
        echo "Déjà installés."
        return
    fi
    echo "softlight a besoin des outils de compilation d'Apple (gratuits, environ 1 Go)."
    ask "Les installer maintenant ? [o/N]" n || fail "outils d'Apple refusés."
    xcode-select --install || true
    echo
    echo "Une fenêtre d'Apple s'est ouverte : clique « Installer », attends la fin,"
    echo "puis relance ce fichier (double-clic)."
    finish
    exit 0
}

rust_tools() {
    step "2/6 Rust"
    if [ -f "$HOME/.cargo/env" ]; then
        # shellcheck disable=SC1091
        . "$HOME/.cargo/env"
    fi
    if command -v rustup >/dev/null 2>&1; then
        echo "rustup est déjà là."
        return
    fi
    if command -v cargo >/dev/null 2>&1; then
        echo "Un Rust sans rustup est installé (Homebrew ?). softlight demande rustup,"
        echo "qui choisit la bonne version tout seul."
    fi
    echo "Rust (l'outil qui compile softlight) va être téléchargé depuis rust-lang.org."
    ask "L'installer maintenant ? [o/N]" n || fail "Rust refusé."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --profile minimal --default-toolchain none
    # shellcheck disable=SC1091
    . "$HOME/.cargo/env"
}

unpack_sources() {
    step "3/6 Sources"
    mkdir -p "$BUILD"
    rm -rf "$BUILD/sources"
    mkdir -p "$BUILD/sources"
    ditto -x -k "$SOURCES_ZIP" "$BUILD/sources"
    # cargo compare les dates : des sources plus vieilles que la dernière
    # compilation sur ce Mac passeraient pour déjà compilées.
    find "$BUILD/sources" -type f -exec touch {} +
    echo "Sources prêtes dans $BUILD/sources"
}

compile() {
    step "4/6 Compilation (5 à 15 minutes la première fois)"
    cd "$BUILD/sources"
    local channel
    channel="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)"
    [ -n "$channel" ] || fail "version de Rust introuvable dans rust-toolchain.toml."
    rustup toolchain install "$channel" --profile minimal -c rustfmt -c clippy
    echo "Journal : $LOG"
    CARGO_TARGET_DIR="$BUILD/target" cargo build --release -p softlight -p sl-test 2>&1 | tee "$LOG"
}

write_info_plist() {
    cat > "$APP/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>softlight</string>
    <key>CFBundleDisplayName</key>
    <string>softlight</string>
    <key>CFBundleExecutable</key>
    <string>softlight</string>
    <key>CFBundleIdentifier</key>
    <string>local.softlight</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.entertainment</string>
    <key>NSLocalNetworkUsageDescription</key>
    <string>softlight envoie le DMX aux nodes Art-Net et sACN du réseau lumière.</string>
    <key>NSInputMonitoringUsageDescription</key>
    <string>softlight lit les manettes et les boîtiers DMX USB.</string>
    <key>NSMicrophoneUsageDescription</key>
    <string>softlight écoute le son pour trouver le tempo ou suivre un timecode.</string>
    <key>NSAudioCaptureUsageDescription</key>
    <string>softlight écoute le son du Mac pour trouver le tempo.</string>
    <key>NSCameraUsageDescription</key>
    <string>softlight montre une caméra ou une carte de capture sur les surfaces choisies.</string>
</dict>
</plist>
PLIST
}

# Les fiches GDTF écrites à la main : une par dossier de gdtf-a-tester qui
# contient un description.xml, zippée sous le nom du dossier (« _ » lu
# comme une espace). Rien n'échoue s'il n'y en a aucune.
copy_gdtf_files() {
    local folder name
    mkdir -p "$DOCUMENTS/gdtf"
    for folder in "$BUILD/sources/gdtf-a-tester/"*/; do
        if [ -f "${folder}description.xml" ]; then
            name="$(basename "$folder" | tr '_' ' ').gdtf"
            rm -f "$DOCUMENTS/gdtf/$name"
            (cd "$folder" && zip -q -r -X "$DOCUMENTS/gdtf/$name" .)
        fi
    done
}

# Tes matériaux, posés à côté de ce fichier. Un matériau déjà là n'est pas
# remplacé : tu as pu le modifier.
copy_materials() {
    local file
    for file in "$HERE/materiaux/"*.fs; do
        if [ -f "$file" ] && [ ! -e "$MATERIALS/$(basename "$file")" ]; then
            cp "$file" "$MATERIALS/"
        fi
    done
}

# Signe l'app entière, sans compte Apple. Signé par le seul compilateur, un
# programme peut se voir refuser le réseau local (Art-Net, sACN) par macOS,
# sans aucune question.
sign_app() {
    if ! codesign --force --sign - "$APP/Contents/MacOS/sl-test" \
        || ! codesign --force --sign - "$APP"; then
        echo "La signature de l'app a échoué : softlight s'ouvre, mais macOS peut"
        echo "bloquer le DMX par le réseau. Envoie ce texte pour qu'on corrige."
    fi
}

make_app() {
    step "5/6 Rangement dans ~/Applications"
    local built="$BUILD/target/release"
    [ -x "$built/softlight" ] || fail "le programme compilé est introuvable ($built/softlight)."
    while pgrep -x softlight >/dev/null 2>&1; do
        echo "softlight est ouvert : ferme-le (bouton rouge), puis appuie sur Entrée."
        read -r _ || true
    done
    rm -rf "$APP"
    mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$MATERIALS"
    cp "$built/softlight" "$built/sl-test" "$APP/Contents/MacOS/"
    write_info_plist
    # softlight cherche « demo » et « materiaux » à côté du programme. Les
    # matériaux restent dans ton dossier, pour survivre aux mises à jour.
    # La démo est dans Resources, avec un lien : codesign n'accepte que des
    # programmes et des liens dans MacOS.
    cp -R "$BUILD/sources/apps/softlight/demo" "$APP/Contents/Resources/demo"
    ln -s ../Resources/demo "$APP/Contents/MacOS/demo"
    cp -R "$BUILD/sources/packs" "$APP/Contents/Resources/packs"
    ln -s ../Resources/packs "$APP/Contents/MacOS/packs"
    ln -s "$MATERIALS" "$APP/Contents/MacOS/materiaux"
    sign_app
    copy_materials
    copy_gdtf_files
    cp "$BUILD/sources/docs/softlight.md" "$DOCUMENTS/mode-d-emploi.md"
    cp "$BUILD/sources/docs/verification-mac.md" "$DOCUMENTS/verification-mac.md"
    echo "Programme : $APP"
    echo "Fiches GDTF et mode d'emploi : $DOCUMENTS"
}

video_tools() {
    step "6/6 ffmpeg (vidéos H.264, ProRes… ; le HAP n'en a pas besoin)"
    local found
    for found in /opt/homebrew/bin/ffmpeg /usr/local/bin/ffmpeg; do
        if [ -x "$found" ]; then
            echo "Déjà là : $found"
            return
        fi
    done
    if command -v ffmpeg >/dev/null 2>&1; then
        echo "Déjà là : $(command -v ffmpeg)"
        return
    fi
    local brew=""
    for found in /opt/homebrew/bin/brew /usr/local/bin/brew; do
        if [ -x "$found" ]; then
            brew="$found"
        fi
    done
    if [ -z "$brew" ]; then
        echo "ffmpeg et Homebrew manquent. Pour les vidéos autres que HAP : installer"
        echo "Homebrew (brew.sh), puis « brew install ffmpeg » dans Terminal."
        return
    fi
    if ask "Installer ffmpeg avec Homebrew ? [o/N]" n; then
        "$brew" install ffmpeg || echo "ffmpeg ne s'est pas installé : softlight marche quand même (HAP)."
    fi
}

main() {
    echo "Installation de softlight"
    check_sources
    apple_tools
    rust_tools
    unpack_sources
    compile
    make_app
    video_tools
    trap - ERR
    echo
    echo "softlight est installé : Launchpad, Spotlight ou ~/Applications."
    echo "Au premier lancement, accepte « Réseau local » (DMX Art-Net / sACN) et,"
    echo "si macOS la demande, « Surveillance de l'entrée » (manettes, boîtiers USB)."
    if ask "Ouvrir softlight maintenant ? [O/n]" o; then
        open "$APP"
    fi
    finish
}

main "$@"
