// La parte de página del plugin, como la busca el CLI de botzcore (`botzcore plugin pack`, que empaqueta `ui.ts`).
// Está escrita con Svelte y Tailwind, que ese CLI no compila: la compila Vite (`bun run build`, de `src/ui.ts` a
// `built/ui.js`, un solo módulo con sus estilos dentro) y aquí solo se entrega lo ya compilado.
// @ts-ignore lo compilado no lleva tipos; los suyos son los de src/kit.ts
export { default } from './built/ui.js';
