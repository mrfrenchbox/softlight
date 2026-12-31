#!/bin/bash
# Fabrique softlight-linux-<date>.tar.gz à partir d'une compilation déjà
# faite (cargo build --release -p softlight -p sl-test -p sl-mcp).
# Utilisé par .github/workflows/linux.yml.
#
#   packaging/linux/fabriquer-archive.sh <dossier release> <dossier de sortie>
set -Eeuo pipefail

BUILT="${1:?dossier de la compilation release}"
OUT="${2:?dossier de sortie}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DATE="$(date +%Y-%m-%d)"
COMMIT="$(git -C "$ROOT" rev-parse --short HEAD)"
NAME="softlight-linux-$DATE"

mkdir -p "$OUT"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
IN="$STAGE/$NAME/softlight"
mkdir -p "$IN/gdtf"

install -m 755 "$BUILT/softlight" "$BUILT/sl-test" "$BUILT/sl-mcp" "$IN/"
cp -r "$ROOT/apps/softlight/demo" "$IN/demo"
cp -r "$ROOT/packs" "$IN/packs"
cp "$ROOT/gdtf-a-tester/"*.gdtf "$IN/gdtf/"
cp "$ROOT/docs/softlight.md" "$IN/mode-d-emploi.md"
# La GPL demande son texte à côté du programme.
cp "$ROOT/LICENSE" "$IN/LICENSE.txt"
cp "$ROOT/THIRD_PARTY.md" "$ROOT/packaging/linux/70-softlight.rules" "$IN/"
install -m 755 "$ROOT/packaging/linux/installer-softlight.sh" "$STAGE/$NAME/"
sed -e "s/{{DATE}}/$DATE/" -e "s/{{COMMIT}}/$COMMIT/" "$ROOT/packaging/linux/LISEZ-MOI.txt" > "$STAGE/$NAME/LISEZ-MOI.txt"

tar -C "$STAGE" --owner=0 --group=0 -czf "$OUT/$NAME.tar.gz" "$NAME"
echo "Prêt : $OUT/$NAME.tar.gz"
