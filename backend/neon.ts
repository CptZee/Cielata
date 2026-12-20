import { defineConfig } from "@neon/config/v1";

export default defineConfig({
  auth: true,
  functions: {
    library: { name: "Cielata library", source: "index.mjs" },
  },
});
