# Hello Page extension

Reference implementation of an Pantheon V1 browser extension. It contributes a
primary-sidebar item and an isolated page, follows the host theme, navigates
through the parent, and stores a visit count in extension-scoped IndexedDB.

The generated `dist/extension.js` and `dist/extension.css` files are committed so
the Python package is installable without Node.js. Rebuild them after changing
`web/src/`:

```bash
pnpm --filter @pantheon/extension-sdk build
pnpm --filter @pantheon/example-hello-extension build
```

Install the package into an Pantheon development environment and restart the
server so entry-point discovery runs again:

```bash
uv pip install -e examples/extensions/hello-page
uv run pantheon extensions doctor pantheon.hello-page
```

For a faster local UI loop, point the explicit development override at the
Python package root and restart the server after rebuilding:

```bash
export PANTHEON_EXTENSION_DEV_BUNDLES="{\"pantheon.hello-page\":\"$PWD/examples/extensions/hello-page/src/pantheon_hello_extension\"}"
```

This override trusts local files and logs a warning at server startup. Never set
it from user-controlled configuration.
