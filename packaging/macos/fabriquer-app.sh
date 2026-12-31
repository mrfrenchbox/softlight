#!/bin/bash
# Fabrique softlight.app et softlight-mac.zip à partir d'une compilation
# déjà faite (cargo build --release -p softlight -p sl-test -p sl-mcp), sur un Mac.
# Utilisé par la fabrication automatique sur GitHub
# (.github/workflows/mac.yml). L'installateur qui compile sur le Mac
# (installer-softlight.command) reste pour ceux qui préfèrent.
#
#   packaging/macos/fabriquer-app.sh <dossier release> <dossier de sortie> [Syphon.framework]
#
# Sans Syphon (fabriquer-syphon.sh), l'app marche, mais ne partage pas
# d'image avec les autres logiciels du Mac, et le dit.
#
# Les matériaux et les projecteurs de l'utilisateur ne sont pas dans l'app :
# softlight les range dans ~/Library/Application Support/softlight
# (data_paths.rs, rien n'est créé dans l'app). La démo et les packs sont dans Resources.
set -Eeuo pipefail

BUILT="${1:?dossier de la compilation release}"
OUT="${2:?dossier de sortie}"
SYPHON="${3:-}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
APP="$OUT/softlight.app"
# Le numéro est celui de l'espace de travail : les programmes le reprennent.
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -1)"
[ -n "$VERSION" ] || { echo "Numéro de version introuvable dans $ROOT/Cargo.toml" >&2; exit 1; }
COMMIT="$(git -C "$ROOT" rev-parse --short HEAD 2>/dev/null || echo inconnu)"

for program in softlight sl-test sl-mcp; do
    [ -x "$BUILT/$program" ] || { echo "Programme introuvable : $BUILT/$program" >&2; exit 1; }
done

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BUILT/softlight" "$BUILT/sl-test" "$BUILT/sl-mcp" "$APP/Contents/MacOS/"
cp -R "$ROOT/apps/softlight/demo" "$APP/Contents/Resources/demo"
# codesign n'accepte que des programmes et des liens dans MacOS.
ln -s ../Resources/demo "$APP/Contents/MacOS/demo"
cp -R "$ROOT/packs" "$APP/Contents/Resources/packs"
ln -s ../Resources/packs "$APP/Contents/MacOS/packs"
if [ -n "$SYPHON" ]; then
    [ -f "$SYPHON/Syphon" ] || { echo "Syphon introuvable : $SYPHON" >&2; exit 1; }
    mkdir -p "$APP/Contents/Frameworks"
    ditto "$SYPHON" "$APP/Contents/Frameworks/Syphon.framework"
else
    echo "Attention : app fabriquée sans Syphon" >&2
fi

cat > "$APP/Contents/Info.plist" <<PLIST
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
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${COMMIT}</string>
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

# Signature sans compte Apple : sans elle, macOS peut refuser le réseau
# local (Art-Net, sACN) sans rien demander.
codesign --force --sign - "$APP/Contents/MacOS/sl-test"
# sl-mcp : le pont entre une IA (Claude) et softlight, lancé par l'IA.
codesign --force --sign - "$APP/Contents/MacOS/sl-mcp"
if [ -n "$SYPHON" ]; then
    codesign --force --sign - "$APP/Contents/Frameworks/Syphon.framework"
fi
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"

STAGE="$OUT/softlight-mac"
rm -rf "$STAGE"
mkdir -p "$STAGE"
ditto "$APP" "$STAGE/softlight.app"
cp "$ROOT/docs/softlight.md" "$STAGE/mode-d-emploi.md"
cp "$ROOT/docs/verification-mac.md" "$STAGE/verification-mac.md"
# La GPL demande son texte à côté du programme.
cp "$ROOT/LICENSE" "$STAGE/LICENSE.txt"
cp "$ROOT/THIRD_PARTY.md" "$STAGE/THIRD_PARTY.md"
sed -e "s/{{DATE}}/$(date +%Y-%m-%d)/" -e "s/{{COMMIT}}/$COMMIT/" "$ROOT/packaging/macos/LISEZ-MOI-app.txt" > "$STAGE/LISEZ-MOI.txt"
(cd "$OUT" && rm -f softlight-mac.zip && ditto -c -k --keepParent softlight-mac softlight-mac.zip)
echo "Prêt : $OUT/softlight-mac.zip"
