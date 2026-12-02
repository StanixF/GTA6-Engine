#!/usr/bin/env bash
# Suite de la branche A (2/12) : portes clippy -> mise en package -> copie a la
# racine -> gravure des infos -> SUPPRESSION des compilations (ordre du fondateur).
# Regle : on ne supprime les target dirs qu'apres avoir grave taille + SHA-256,
# et on ne livre que si toutes les portes sont a zero.
set -u
root="/d/Grand Theft Auto VI"
proof="$root/preuves/2026-12-02"
log="$proof/apres-build.log"
export CARGO_TARGET_DIR='D:\Grand Theft Auto VI\sdk\Build\rust'
export RUSTUP_TOOLCHAIN=1.98.1

echo "=== depart $(date -Is) ===" >> "$log"

cd "$root/sdk/Engine" || exit 1
for step in "clippy workspace:clippy --workspace --all-targets -- -D warnings" \
            "clippy diag:clippy -p gta6 --profile diag --features diagnostics -- -D warnings" \
            "clippy graphics diag:clippy -p gta6-graphics --features diagnostics -- -D warnings"; do
  nom="${step%%:*}"; args="${step#*:}"
  echo "--- $nom $(date -Is)" >> "$log"
  # shellcheck disable=SC2086
  cargo $args >> "$log" 2>&1
  echo "$nom : code $?" >> "$log"
done

if grep -qE "^clippy .* : code [1-9]" "$log"; then
  echo "PORTES ROUGES : ni livraison ni nettoyage" >> "$log"
  exit 2
fi

echo "=== mise en package $(date -Is) ===" >> "$log"
cd "$root" || exit 1
powershell -NoProfile -ExecutionPolicy Bypass -File 'sdk\Tools\Build\package.ps1' \
  -Configuration release -NoPublish >> "$log" 2>&1
pkg=$?
echo "package : code $pkg" >> "$log"
staged='sdk/Build/package/release/GTA6.exe'
[ "$pkg" -ne 0 ] || [ ! -f "$staged" ] && { echo "PACKAGE ECHECHE : ni copie ni nettoyage" >> "$log"; exit 3; }

# Predécesseur conservé hors du dépôt (les exécutables ne sont pas suivis).
cp -f GTA6.exe "$proof/GTA6-predecesseur-$(stat -c%s GTA6.exe).exe"
cp -f "$staged" GTA6.exe
sha_new=$(certutil -hashfile GTA6.exe SHA256 | sed -n 2p | tr -d ' ')
sha_staged=$(certutil -hashfile "$staged" SHA256 | sed -n 2p | tr -d ' ')
size=$(stat -c%s GTA6.exe)
echo "=== gravure ===" >> "$log"
echo "exe livré : taille $size sha256 $sha_new" >> "$log"
echo "exe staging : sha256 $sha_staged" >> "$log"
echo "commit source : $(git -C "$root" rev-parse HEAD)" >> "$log"
echo "rustc : $(rustc -vV | head -1)" >> "$log"
[ "$sha_new" = "$sha_staged" ] && echo "correspondance staging = racine : OUI" >> "$log" \
  || echo "correspondance staging = racine : NON" >> "$log"

echo "=== suppression des compilations $(date -Is) ===" >> "$log"
before=$(df -B1 --output=avail /d | tail -1)
rm -rf sdk/Build/rust sdk/Build/rust-diag sdk/Build/rust-price sdk/Build/rust-diag-rtscale
after=$(df -B1 --output=avail /d | tail -1)
python -c "print('recupere %.2f Go ; libre desormais %.0f Go' % (($after-$before)/2**30, $after/2**30))" >> "$log"
df -h /d | tail -1 >> "$log"
echo "=== fin $(date -Is) ===" >> "$log"
