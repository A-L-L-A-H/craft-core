# The marketplace

`index.json` lists the plugins this marketplace has. Each entry names the plugin, where its
module is, the module's digest, the publisher's public key, and a signature over that digest.

The board checks the digest and the signature before it keeps a plugin, and pins the publisher's
key the first time it sees it. A publisher whose key changed is refused until
`craft-zero plugin trust <name> --reset` says otherwise.

To publish a plugin:

```sh
tools/publish-plugin.sh <plugin folder> <private key.pem>
```

The script signs the module, copies it and its manifest here, and writes the entry into
`index.json`. Commit what it writes and push: this folder is served by GitHub Pages, and the
board fetches `index.json` from there.

The key is the publisher's own. Keep it safe: whoever holds it can publish plugins under that
name, and the board pins the key the first time it sees it.
