#!/bin/sh
# Publishes a plugin to the marketplace: signs the module and adds it to the index.
#
#   tools/publish-plugin.sh <folder> <private-key.pem>
#
# The folder holds the plugin's manifest and its module. The key is the publisher's, and the
# public key goes into the index, so the board can check what it downloads.
#
# The module and the index are committed and served by GitHub Pages, so run this from a clone of
# the repository and commit what it writes.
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
description=$(sed -n 's/.*"description"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$manifest" | head -1)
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
# openssl signs in ASN.1 DER, while the board reads the raw form: the two numbers r and s, 32
# bytes each, side by side. So the DER is taken apart here.
signature=$(openssl dgst -sha256 -sign "$key" "$module" | python3 -c '
import base64, sys
der = sys.stdin.buffer.read()

def number(b, at):
    assert b[at] == 0x02, b[at]
    size = b[at + 1]
    return b[at + 2:at + 2 + size].lstrip(b"\x00"), at + 2 + size

at = 2  # past the SEQUENCE header
r, at = number(der, at)
s, at = number(der, at)
raw = r.rjust(32, b"\x00") + s.rjust(32, b"\x00")
sys.stdout.write(base64.b64encode(raw).decode())
')

# The publisher's public key, in the form the board reads: compressed, in hex.
public=$(openssl ec -in "$key" -pubout -conv_form compressed -outform DER 2>/dev/null | tail -c 33 | od -An -tx1 | tr -d ' \n')

here=$(cd "$(dirname "$0")/.." && pwd)
artifacts="$here/registry/artifacts"
mkdir -p "$artifacts"
cp "$module" "$artifacts/$name-$version.wasm"
cp "$manifest" "$artifacts/$name-$version.json"

base="https://a-l-l-a-h.github.io/craft-core/registry/artifacts"
entry_json=$(cat <<JSON
  {
    "name": "$name",
    "version": "$version",
    "description": "$description",
    "url": "$base/$name-$version.wasm",
    "manifest_url": "$base/$name-$version.json",
    "digest": "$digest",
    "publisher_key": "$public",
    "signature": "$signature"
  }
JSON
)

# The index keeps the newest version of each plugin, so the entry for this one replaces the
# one it supersedes.
index="$here/registry/index.json"
python3 - "$index" "$name" <<PY
import json, sys
index, name = sys.argv[1], sys.argv[2]
entry = json.loads('''$entry_json''')
try:
    with open(index) as f:
        listing = json.load(f)
except FileNotFoundError:
    listing = {"plugins": []}
plugins = [p for p in listing.get("plugins", []) if p.get("name") != name]
plugins.append(entry)
plugins.sort(key=lambda p: p.get("name", ""))
with open(index, "w") as f:
    json.dump({"plugins": plugins}, f, indent=2)
    f.write("\n")
PY

echo "signed $name $version"
echo "  digest: $digest"
echo "  key:    $public"
echo "the index and the module are written; commit them and push for the marketplace to show it"
