import { defineConfig } from "@neon/config/v1";

export default defineConfig({
  auth: true,
  functions: {
    metrics: { name: "Cielata analytics", source: "metrics.mjs" },
    library: { name: "Cielata library", source: "index.mjs" },
  },
});
