import type { PluginKit } from './kit.ts';

// Fuera de Vendebot Plus no hay con qué trabajar: lo que es solo de Vendebot (`kit.vendebot`: sus bots, sus
// conversaciones) se lo da Plus a cada plugin que coloca, y quien lo enseña por su cuenta (los ajustes de Vendebot,
// en «Plugins», o su página propia) solo da lo de botzcore. Ahí no se pinta: se dice dónde se usa, y se lleva.

/** Si quien lo enseña no es Vendebot Plus. */
export const outside = (kit: PluginKit): boolean => !(kit as Partial<PluginKit>).vendebot;

/** En lugar de su página: dónde se usa, con el enlace a su sección en Vendebot Plus. Devuelve cómo quitarlo. */
export function pointed(into: HTMLElement, kit: PluginKit): () => void {
	const note = document.createElement('p');
	note.style.cssText = 'margin:0;font-size:0.8125rem;line-height:1.45;color:var(--color-muted)';
	const link = document.createElement('a');
	link.href = `/plugin/plus/${kit.plugin.id}`;
	link.textContent = 'Abrir en Vendebot Plus';
	link.style.cssText = 'color:var(--color-ink);text-decoration:underline;text-decoration-color:var(--color-line-strong);text-underline-offset:0.2em';
	note.append(`${kit.plugin.name} se usa dentro de Vendebot Plus, que tiene que estar encendido. `, link);
	into.append(note);
	return () => note.remove();
}
