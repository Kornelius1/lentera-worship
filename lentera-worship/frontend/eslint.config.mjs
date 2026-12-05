export default [
  {
    files: ["**/*.js"],
    languageOptions: {
      ecmaVersion: 2025,
      sourceType: "module",
      globals: { document: "readonly", window: "readonly", console: "readonly", navigator: "readonly", localStorage: "readonly", requestAnimationFrame: "readonly", setTimeout: "readonly", clearTimeout: "readonly", setInterval: "readonly", clearInterval: "readonly", URL: "readonly", fetch: "readonly", ResizeObserver: "readonly", HTMLElement: "readonly", Event: "readonly", KeyboardEvent: "readonly", MouseEvent: "readonly", PointerEvent: "readonly", DOMParser: "readonly", structuredClone: "readonly", performance: "readonly" },
    },
    rules: {
      "no-unused-vars": "warn",
    },
  },
];