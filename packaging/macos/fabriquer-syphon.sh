#!/bin/bash
# Fabrique Syphon.framework (partage d'images entre logiciels d'un même Mac)
# à partir de ses sources, sur un Mac avec Xcode. softlight ne garde pas ces
# sources : la version est fixée ici. Licence BSD : voir THIRD_PARTY.md.
#
#   packaging/macos/fabriquer-syphon.sh <dossier de sortie>
set -Eeuo pipefail

OUT="${1:?dossier de sortie}"
# github.com/Syphon/Syphon-Framework, lu et choisi le 31 décembre 2026.
REVISION=f13dd7e56f01ab324f136d8832c2eb8e3d049880

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
git init -q "$WORK/source"
git -C "$WORK/source" fetch -q --depth 1 https://github.com/Syphon/Syphon-Framework.git "$REVISION"
git -C "$WORK/source" checkout -q FETCH_HEAD

# Mêmes processeur et macOS le plus ancien que softlight.app.
xcodebuild -quiet -project "$WORK/source/Syphon.xcodeproj" -scheme Syphon -configuration Release \
    -derivedDataPath "$WORK/build" ARCHS=arm64 ONLY_ACTIVE_ARCH=NO MACOSX_DEPLOYMENT_TARGET=11.0 \
    CODE_SIGNING_ALLOWED=NO build

mkdir -p "$OUT"
rm -rf "$OUT/Syphon.framework"
ditto "$WORK/build/Build/Products/Release/Syphon.framework" "$OUT/Syphon.framework"
[ -f "$OUT/Syphon.framework/Syphon" ] || { echo "Syphon n'a pas été fabriqué" >&2; exit 1; }
echo "Prêt : $OUT/Syphon.framework"
