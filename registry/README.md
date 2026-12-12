# The marketplace

`index.json` lists the plugins this marketplace has. Each entry names the plugin, where its
module is, the module's digest, the publisher's public key, and a signature over that digest.

The board checks the digest and the signature before it keeps a plugin, and pins the publisher's
key the first time it sees it. A publisher whose key changed is refused until
`craft-core plugin trust <name> --reset` says otherwise.

To publish a plugin:

```sh
tools/publish-plugin.sh <plugin folder> <private key.pem>
```

The script signs the module, copies it and its manifest here, and writes the entry to add to
`index.json`.
