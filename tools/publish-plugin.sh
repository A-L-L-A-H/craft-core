#!/bin/sh
# Publishes a plugin to the marketplace: signs the module and adds it to the index.
#
#   tools/publish-plugin.sh <folder> <private-key.pem>
#
# The folder holds the plugin's manifest and its module. The key is the publisher's, and the
# public key goes into the index, so the board can check what it downloads.
set -eu

folder=${1:-}
key=${2:-}
if [ -z "$folder" ] || [ -z "$key" ]; then
  echo "usage: $0 <plugin folder> <private key.pem>" >&2
  exit 1
fi

manifest="$folder/plugin.json"
if [ ! -f "$manifest" ]; then
  echo "$manifest is not there; a plugin needs a manifest" >&2
  exit 1
fi

name=$(sed -n 's/.*"name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$manifest" | head -1)
version=$(sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$manifest" | head -1)
entry=$(sed -n 's/.*"entry"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$manifest" | head -1)
if [ -z "$name" ] || [ -z "$version" ] || [ -z "$entry" ]; then
  echo "$manifest must name the plugin, its version and its module" >&2
  exit 1
fi

module="$folder/$entry"
if [ ! -f "$module" ]; then
  echo "$module is not there" >&2
  exit 1
fi

# The digest the signature is over, and the signature itself.
digest=$(sha256sum "$module" | cut -d' ' -f1)
signature=$(openssl dgst -sha256 -sign "$key" "$module" | base64 | tr -d '\n')

# The publisher's public key, in the form the board reads: compressed, in hex.
public=$(openssl ec -in "$key" -pubout -conv_form compressed -outform DER 2>/dev/null | tail -c 33 | od -An -tx1 | tr -d ' \n')

here=$(dirname "$0")/..
mkdir -p "$here/registry/artifacts"
cp "$module" "$here/registry/artifacts/$name-$version.wasm"
cp "$manifest" "$here/registry/artifacts/$name-$version.json"

cat > "$here/registry/artifacts/$name-$version.entry.json" <<JSON
{
  "name": "$name",
  "version": "$version",
  "description": "",
  "url": "https://A-L-L-A-H.github.io/craft-core/registry/artifacts/$name-$version.wasm",
  "digest": "$digest",
  "publisher_key": "$public",
  "signature": "$signature"
}
JSON

echo "signed $name $version"
echo "  digest: $digest"
echo "  key:    $public"
echo "add the entry above to registry/index.json, and the manifest to registry/artifacts/$name-$version.json"
