import { defineConfig } from 'vite';

// Relative base so the build works under the GitHub Pages project path.
// es2022 for the top-level `await` that loads the wasm module.
export default defineConfig({ base: './', build: { target: 'es2022' } });
