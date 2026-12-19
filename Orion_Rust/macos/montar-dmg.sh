#!/usr/bin/env bash
# Monta Orion.app e o .dmg do macOS a partir do binário já compilado (F27.05). Roda no Mac (CI ou local).
#
# Uso: Orion_Rust/macos/montar-dmg.sh <pasta-de-saída> <orion-arm64> [<orion-x86_64>]
#   Com os dois binários, junta num universal (lipo) que roda em Mac Apple Silicon e Intel.
#
# Assinatura (opcional, por variável de ambiente; nada aqui cria conta nem certificado):
#   MACOS_SIGNING_IDENTITY  nome do certificado "Developer ID Application: ..." já no chaveiro.
#                           Sem ele, a assinatura é ad hoc: abre no Mac, mas o Gatekeeper pede
#                           "Abrir" na primeira vez (botão direito › Abrir).
# Notarização (opcional, só com a assinatura acima):
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD (senha de app do appleid.apple.com).
#   Com os três, o .dmg vai ao notarytool, espera a aprovação e recebe o grampo (stapler).
# Outros: ORION_BUNDLE_ID (padrão com.orion.assistente, o mesmo rótulo do início automático),
#         ORION_BUILD (número do build; padrão o run do CI ou 1), MACOS_MIN (padrão 11.0).
set -euo pipefail

aqui="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
raiz="$(cd "$aqui/.." && pwd)"
saida="${1:?pasta de saída}"
bin_a="${2:?binário orion}"
bin_b="${3:-}"

versao=$(sed -n '/^\[workspace.package\]/,/^\[/{s/^version *= *"\(.*\)"/\1/p;}' "$raiz/Cargo.toml" | head -1)
[ -n "$versao" ] || { echo "versão não encontrada no Cargo.toml" >&2; exit 1; }
bundle_id="${ORION_BUNDLE_ID:-com.orion.assistente}"
build="${ORION_BUILD:-${GITHUB_RUN_NUMBER:-1}}"
macos_min="${MACOS_MIN:-11.0}"

mkdir -p "$saida"
saida="$(cd "$saida" && pwd)"
app="$saida/Orion.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

# 1. Executável (universal quando vierem os dois)
if [ -n "$bin_b" ]; then
  lipo -create -output "$app/Contents/MacOS/orion" "$bin_a" "$bin_b"
else
  cp "$bin_a" "$app/Contents/MacOS/orion"
fi
chmod 755 "$app/Contents/MacOS/orion"
lipo -info "$app/Contents/MacOS/orion"

# 2. Info.plist
sed -e "s/@VERSAO@/$versao/g" -e "s/@BUILD@/$build/g" -e "s/@BUNDLE_ID@/$bundle_id/g" -e "s/@MACOS_MIN@/$macos_min/g" \
  "$aqui/Info.plist.in" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
printf 'APPL????' > "$app/Contents/PkgInfo"

# 3. Ícone (.icns) a partir do PNG do repositório
png="$raiz/../assets/orion.png"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
set_="$tmp/orion.iconset"
mkdir -p "$set_"
for t in 16 32 128 256 512; do
  sips -z "$t" "$t" "$png" --out "$set_/icon_${t}x${t}.png" >/dev/null
  d=$((t * 2))
  sips -z "$d" "$d" "$png" --out "$set_/icon_${t}x${t}@2x.png" >/dev/null
done
iconutil -c icns "$set_" -o "$app/Contents/Resources/orion.icns"

# 4. Assinatura do app
ent="$aqui/orion.entitlements"
if [ -n "${MACOS_SIGNING_IDENTITY:-}" ]; then
  echo "assinando com: $MACOS_SIGNING_IDENTITY"
  codesign --force --options runtime --timestamp --entitlements "$ent" --sign "$MACOS_SIGNING_IDENTITY" "$app"
else
  echo "sem MACOS_SIGNING_IDENTITY: assinatura ad hoc (sem notarização)"
  codesign --force --entitlements "$ent" --sign - "$app"
fi
codesign --verify --strict --verbose=2 "$app"

# 5. Imagem de disco: o app e um atalho para Aplicativos
dmg="$saida/Orion-$versao-macOS.dmg"
rm -f "$dmg"
pal="$tmp/dmg"
mkdir -p "$pal"
cp -R "$app" "$pal/"
ln -s /Applications "$pal/Applications"
hdiutil create -volname "Orion $versao" -srcfolder "$pal" -ov -format UDZO -fs HFS+ "$dmg"

if [ -n "${MACOS_SIGNING_IDENTITY:-}" ]; then
  codesign --force --timestamp --sign "$MACOS_SIGNING_IDENTITY" "$dmg"
  if [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ] && [ -n "${APPLE_APP_PASSWORD:-}" ]; then
    echo "notarizando (pode levar alguns minutos)"
    xcrun notarytool submit "$dmg" --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD" --wait --timeout 30m
    xcrun stapler staple "$dmg"
    xcrun stapler validate "$dmg"
    spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
  else
    echo "assinado sem notarizar: faltam APPLE_ID, APPLE_TEAM_ID ou APPLE_APP_PASSWORD"
  fi
fi

(cd "$saida" && shasum -a 256 "$(basename "$dmg")" | tee "$(basename "$dmg").sha256")
echo "pronto: $dmg"
