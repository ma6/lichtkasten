// Measurement for large folders (#87): `LK_PERF=1 npx vitest run --config vitest.perf.config.js src/lib/perf.test.ts`.
// With Svelte's browser runtime, so $state behaves as in the app (the
// normal tests get the server runtime, where state is a plain object).
import { defineConfig, mergeConfig } from "vite";
import base from "./vite.config.js";

export default defineConfig((env) =>
  mergeConfig(base(env), { resolve: { conditions: ["browser"] }, test: { environment: "happy-dom", testTimeout: 600_000 } }),
);
