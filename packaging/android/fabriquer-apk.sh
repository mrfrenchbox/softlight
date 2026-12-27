#!/usr/bin/env bash
# Fabrique l'appli Android (la télécommande) : release/softlight-android.apk.
# Sans Gradle ni bibliothèque : les outils du SDK Android, un par un.
#
# Il faut javac (Java 17 ou plus) et ANDROID_HOME, comme sur les machines de
# GitHub (.github/workflows/android.yml).
#
# Signature : une mise à jour ne s'installe que signée par la même clé.
#   ANDROID_CLE       fichier de la clé (keystore)
#   ANDROID_CLE_MDP   son mot de passe
# Sans elles : une clé d'essai jetable, et il faudra désinstaller l'appli
# avant d'installer la suivante.
set -euo pipefail
cd "$(dirname "$0")/../.."

MIN_SDK=26 # Android 8
TARGET_SDK=35

newest() { printf '%s\n' "$1"/* | sort -V | tail -1; }
TOOLS=${ANDROID_TOOLS:-$(newest "$ANDROID_HOME/build-tools")}
PLATFORM=${ANDROID_PLATFORM:-$ANDROID_HOME/platforms/android-$TARGET_SDK/android.jar}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/classes" "$work/tests" "$work/dex" release

# Les règles sans téléphone, d'abord.
javac -encoding UTF-8 -d "$work/tests" android/src/io/github/mrfrenchbox/softlight/Place.java $(find android/test -name '*.java')
java -cp "$work/tests" io.github.mrfrenchbox.softlight.PlaceTest

version=$(sed -n '/^\[workspace.package\]/,/^$/s/^version *= *"\(.*\)"/\1/p' Cargo.toml)
code=${ANDROID_VERSION_CODE:-$(git rev-list --count HEAD)}

"$TOOLS/aapt2" compile --dir android/res -o "$work/res.zip"
"$TOOLS/aapt2" link -I "$PLATFORM" --manifest android/AndroidManifest.xml \
    --min-sdk-version $MIN_SDK --target-sdk-version $TARGET_SDK \
    --version-code "$code" --version-name "$version+$code" \
    -o "$work/app.apk" "$work/res.zip"
javac -encoding UTF-8 -Xlint:all,-options,-classfile -Werror --release 11 -classpath "$PLATFORM" -d "$work/classes" $(find android/src -name '*.java')
"$TOOLS/d8" --release --min-api $MIN_SDK --lib "$PLATFORM" --output "$work/dex" $(find "$work/classes" -name '*.class')
jar --update --no-manifest --file "$work/app.apk" -C "$work/dex" classes.dex
"$TOOLS/zipalign" -f 4 "$work/app.apk" "$work/aligned.apk"

if [ -n "${ANDROID_CLE:-}" ]; then
    key=$ANDROID_CLE
    : "${ANDROID_CLE_MDP:?mot de passe de la clé manquant}"
else
    echo "Pas de clé : signature d'essai, jetable." >&2
    key=$work/essai.jks
    export ANDROID_CLE_MDP=android
    keytool -genkeypair -keystore "$key" -storepass:env ANDROID_CLE_MDP -alias softlight -keyalg RSA -keysize 2048 -validity 10000 -dname CN=softlight-essai 2>/dev/null
fi
"$TOOLS/apksigner" sign --ks "$key" --ks-pass env:ANDROID_CLE_MDP --out release/softlight-android.apk "$work/aligned.apk"
"$TOOLS/apksigner" verify release/softlight-android.apk
rm -f release/softlight-android.apk.idsig
echo "release/softlight-android.apk ($version+$code)"
