import { resolve } from "node:path";

export default {
  resolve: {
    alias: {
      "@pantheon/extension-sdk": resolve(
        __dirname,
        "../../../../sdks/web-extension/src/index.ts",
      ),
    },
  },
  build: {
    outDir: resolve(__dirname, "../src/pantheon_hello_extension/dist"),
    emptyOutDir: true,
    lib: {
      entry: resolve(__dirname, "src/main.ts"),
      name: "PantheonHelloExtension",
      formats: ["iife"],
      fileName: () => "extension.js",
    },
    rollupOptions: {
      output: {
        assetFileNames: (asset) =>
          asset.names.some((name) => name.endsWith(".css"))
            ? "extension.css"
            : "[name][extname]",
      },
    },
  },
};
