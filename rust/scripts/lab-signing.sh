# Throwaway signing for a Mac without the real identity. Sourced by update-lab.sh and scripts/rune/publish-update.sh.
#
# codesign finds an identity only through the user's keychain search list. That list lives under $HOME, so everything
# here runs with a HOME of its own: the login keychain and the real list never change.
#
#   lab_signing_setup <folder> <team>...   a keychain in <folder>, with a self-signed certificate for each team
#   lab_sha1 <team>                        the certificate's SHA-1, which is what `codesign --sign` takes
#   in_lab_home <command>...               run something that has to see that keychain

in_lab_home() { HOME=$LAB_SIGNING/home "$@"; }

lab_sha1() { /usr/bin/openssl x509 -in "$LAB_SIGNING/$1/cert.pem" -noout -fingerprint -sha1 | sed 's/.*=//; s/://g'; }

lab_make_identity() {
  local dir=$LAB_SIGNING/$1
  mkdir -p "$dir"
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 2 -keyout "$dir/key.pem" -out "$dir/cert.pem" \
    -config <(printf '%s\n' '[req]' 'distinguished_name=dn' 'x509_extensions=ext' 'prompt=no' '[dn]' "CN=Clawban lab $1" \
      "OU=$1" '[ext]' 'basicConstraints=critical,CA:false' 'keyUsage=critical,digitalSignature' \
      'extendedKeyUsage=critical,codeSigning') 2>/dev/null
  /usr/bin/openssl pkcs12 -export -inkey "$dir/key.pem" -in "$dir/cert.pem" -out "$dir/id.p12" -passout pass:lab
  in_lab_home security import "$dir/id.p12" -k "$LAB_KEYCHAIN" -P lab -T /usr/bin/codesign >/dev/null
}

lab_signing_setup() {
  local team
  LAB_SIGNING=$1 LAB_KEYCHAIN=$1/lab.keychain-db
  shift
  mkdir -p "$LAB_SIGNING/home/Library/Preferences" "$LAB_SIGNING/home/Library/Keychains"
  in_lab_home security create-keychain -p lab "$LAB_KEYCHAIN"
  in_lab_home security set-keychain-settings "$LAB_KEYCHAIN"
  in_lab_home security unlock-keychain -p lab "$LAB_KEYCHAIN"
  in_lab_home security list-keychains -d user -s "$LAB_KEYCHAIN"
  for team in "$@"; do lab_make_identity "$team"; done
  in_lab_home security set-key-partition-list -S apple-tool:,apple: -s -k lab "$LAB_KEYCHAIN" >/dev/null 2>&1
}
