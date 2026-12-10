import tailwindcss from '@tailwindcss/vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

// La parte de página del plugin, como botzcore la baja de su enlace: un solo módulo (built/ui.js, que el ui.ts de la raíz entrega al CLI de botzcore) con todo dentro,
// sus estilos también, que pone en una sombra propia (src/ui.ts).
export default defineConfig({
	// `__NAVEGADOR_PUENTE__`: solo al trabajar en él (scripts/dev.ts), por dónde la página habla con el programa sin
	// motor de por medio. Publicado, nada.
	define: { 'process.env.NODE_ENV': JSON.stringify('production'), __NAVEGADOR_PUENTE__: JSON.stringify(process.env.NAVEGADOR_PUENTE ?? '') },
	plugins: [tailwindcss(), svelte({ compilerOptions: { css: 'injected', runes: ({ filename }) => (filename.split(/[/\\]/).includes('node_modules') ? undefined : true) } })],
	build: {
		target: 'es2023',
		outDir: 'built',
		emptyOutDir: true,
		lib: { entry: 'src/ui.ts', formats: ['es'], fileName: () => 'ui.js' },
		rolldownOptions: { output: { codeSplitting: false } }
	}
});
