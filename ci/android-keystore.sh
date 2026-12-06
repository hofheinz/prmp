#!/bin/sh
# Decodes and checks the release signing key for CI, then prints shell
# assignments for Gradle (PRMP_KEYSTORE, passwords, alias) to stdout.
# Input: KEYSTORE_B64, STORE_PASS, KEY_PASS (optional), KEY_ALIAS, OUT.
# Tolerates line breaks in the base64 and trailing whitespace in the
# passwords; never prints secret values.
set -eu
err() { echo "::error::$*" >&2; exit 1; }

printf '%s' "$KEYSTORE_B64" | tr -d ' \r\n\t' | base64 -d > "$OUT" 2>/dev/null \
  || err "ANDROID_KEYSTORE_BASE64 is not valid base64 (create it with: base64 -w0 prmp-release.p12)."
[ -s "$OUT" ] || err "ANDROID_KEYSTORE_BASE64 decodes to an empty file."

trim() { printf '%s' "$1" | sed -e 's/[[:space:]]*$//' -e 's/^[[:space:]]*//'; }
try_list() { keytool -list -keystore "$OUT" -storetype "$1" -storepass "$2" >/dev/null 2>&1; }

kind=$(od -An -tx1 -N4 "$OUT" | tr -d ' ')
case $kind in
  feedfeed) store_type=JKS; what="a JKS keystore" ;;
  30*) store_type=PKCS12; what="a PKCS#12 file" ;;
  *) err "ANDROID_KEYSTORE_BASE64 does not decode to a keystore (first bytes $kind)." ;;
esac
store_pass=""
for p in "$STORE_PASS" "$(trim "$STORE_PASS")"; do
  if try_list "$store_type" "$p"; then store_pass=$p; break; fi
done
if [ -z "$store_pass" ]; then
  err "ANDROID_KEYSTORE_PASSWORD does not open the keystore (the decoded file, $(wc -c < "$OUT") bytes, is $what). Check it locally with: keytool -list -keystore prmp-release.p12"
fi
[ "$store_pass" = "$STORE_PASS" ] || echo "::warning::ANDROID_KEYSTORE_PASSWORD has leading/trailing whitespace; ignored it." >&2

alias=$(trim "$KEY_ALIAS")
aliases=$(keytool -list -v -keystore "$OUT" -storetype "$store_type" -storepass "$store_pass" 2>/dev/null \
  | sed -n 's/^Alias name: //p')
if ! printf '%s\n' "$aliases" | grep -qxF "$alias"; then
  n=$(printf '%s\n' "$aliases" | grep -c . || true)
  if [ "$n" = 1 ]; then
    echo "::warning::ANDROID_KEY_ALIAS does not name the key in the keystore; using its only key, \"$aliases\"." >&2
    alias=$aliases
  else
    err "ANDROID_KEY_ALIAS does not name a key in the keystore; it holds: $(printf '%s' "$aliases" | tr '\n' ' ')"
  fi
fi

# The key password: the separate secret if set, else the store password
# (always the same for keys made with openssl pkcs12).
key_ok() {
  [ -n "$1" ] && keytool -certreq -keystore "$OUT" -storetype "$store_type" -storepass "$store_pass" \
    -alias "$alias" -keypass "$1" >/dev/null 2>&1
}
key_pass=""
for p in "$KEY_PASS" "$(trim "$KEY_PASS")" "$store_pass"; do
  if key_ok "$p"; then key_pass=$p; break; fi
done
[ -n "$key_pass" ] || err "The key \"$alias\" has its own password that neither ANDROID_KEY_PASSWORD nor ANDROID_KEYSTORE_PASSWORD opens."

echo "Signing key OK: $store_type keystore, key \"$alias\"." >&2
# Shell assignments, single-quoted so any character in a password is safe.
q() { printf "%s='%s'\n" "$1" "$(printf '%s' "$2" | sed "s/'/'\\\\''/g")"; }
q PRMP_KEYSTORE "$OUT"
q PRMP_KEYSTORE_TYPE "$store_type"
q PRMP_KEY_ALIAS "$alias"
q PRMP_KEYSTORE_PASSWORD "$store_pass"
q PRMP_KEY_PASSWORD "$key_pass"
