import {
  bunRules,
  bunTestRules,
  library,
  type LintConfig,
} from "@stll/oxlint-config";
import {
  portableSafetyPluginSpecifiers,
  portableSafetyRules,
} from "@stll/oxlint-plugin";

const config: LintConfig = library({
  // NAPI CLI outputs; scripts/build-native.mjs and fix-napi-loader.mjs own these artifacts.
  ignorePatterns: [
    "*.node",
    "npm/",
    "index.cjs",
    "index.d.cts",
    "*.wasi.cjs",
    "*.wasi-browser.js",
    "browser.js",
    "wasi-worker.mjs",
    "wasi-worker-browser.mjs",
  ],
  jsPlugins: [...portableSafetyPluginSpecifiers],
  rules: { ...bunRules, ...portableSafetyRules },
  overrides: [
    {
      files: ["**/*.{test,spec}.{ts,tsx,mts,cts,js,jsx,mjs,cjs}"],
      rules: bunTestRules,
    },
  ],
});

export default config;
