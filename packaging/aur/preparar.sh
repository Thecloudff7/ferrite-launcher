#!/bin/bash
# Genera en una carpeta los archivos que van al repositorio de AUR para una versión publicada.
# Necesita makepkg (Arch) y no se puede ejecutar como root.
# Uso: preparar.sh 0.4.0 carpeta
set -euo pipefail

version=${1:?Falta la versión}
out=${2:?Falta la carpeta de salida}
here=$(cd "$(dirname "$0")" && pwd)

# pacman no admite guiones en la versión, así que las previas (0.5.0-beta) no van a AUR.
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Versión no válida para AUR: $version" >&2; exit 1; }

mkdir -p "$out"
cp "$here"/ferrite-launcher.{sh,desktop} "$out/"
sed "s/@VERSION@/$version/" "$here/PKGBUILD" > "$out/PKGBUILD"
cd "$out"
sums=$(mktemp)
sed '/^@SUMS@$/d' PKGBUILD > PKGBUILD.sin-sumas
makepkg -p PKGBUILD.sin-sumas --geninteg > "$sums"
grep -q '^sha256sums=' "$sums"
sed -i -e "/^@SUMS@\$/{r $sums" -e 'd}' PKGBUILD
rm PKGBUILD.sin-sumas "$sums"
makepkg --printsrcinfo > .SRCINFO
