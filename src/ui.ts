import { mount, unmount } from 'svelte';
import styles from './navegador.css?inline';
import Page from './Page.svelte';
import { browsing, isBusiness, machineOf, profileOf, reached } from './browsing.svelte.ts';
import type { PluginKit, PluginParts } from './kit.ts';
import { outside, pointed } from './outside.ts';

// Lo que el Navegador le da a Vendebot (kit.ts): su página, con el navegador del negocio a la vista, y con cada bot,
// el navegador de ese bot. Se pinta en una
// sombra propia, con sus estilos dentro, para no depender de la hoja de quien la enseña ni tocarla. Los colores y el
// tema sí llegan de la página, los de botzcore, porque las variables de CSS cruzan la sombra.

/**
 * Cada `rem` de la hoja, en el tamaño base de Vendebot (--vb-rem, 14px), y no en el de la página (16px). Menos en las
 * condiciones de @media y @container, que miden la ventana y donde `var()` no vale.
 */
const measured = (css: string) =>
	css.replace(/(@(?:media|container)[^{]*)|(-?(?:\d+\.?\d*|\.\d+))rem\b/g, (_, condition: string | undefined, size: string) => condition ?? `calc(${size} * var(--vb-rem, 14px))`);

let sheet: CSSStyleSheet | undefined;
function sheeted(): CSSStyleSheet {
	if (sheet) return sheet;
	const css = measured(styles);
	// Las propiedades registradas (@property) no valen dentro de una sombra: se registran en la página, una vez.
	const registered = css.match(/@property\s+[^{]+\{[^}]*\}/g) ?? [];
	if (registered.length && !document.getElementById('vendebot-navegador-properties')) {
		const style = document.createElement('style');
		style.id = 'vendebot-navegador-properties';
		style.textContent = registered.join('\n');
		document.head.append(style);
	}
	sheet = new CSSStyleSheet();
	sheet.replaceSync(css);
	return sheet;
}

/** Pinta el navegador del negocio, o el de uno de sus bots, en la caja que da Vendebot. */
function drawn(into: HTMLElement, kit: PluginKit, bot?: string) {
	const host = document.createElement('div');
	host.style.height = '100%';
	const root = host.attachShadow({ mode: 'open' });
	root.adoptedStyleSheets = [sheeted()];
	const target = document.createElement('div');
	target.className = 'navegador';
	target.style.height = '100%';
	root.append(target);
	into.append(host);
	// Mientras su página está a la vista, el navegador se mira; al irse, se deja de mirar, y él solo deja de dar imágenes.
	const leave = browsing.watch(kit, bot);
	const app = mount(Page, { target, props: { compact: bot !== undefined } });
	return () => {
		leave();
		void unmount(app);
		host.remove();
	};
}

/**
 * Mientras Vendebot está abierto: cuando un bot se pone a usar su navegador (o pide enseñarlo), le pide a Vendebot que
 * se lo enseñe a su persona, que así lo ve sin ir a buscarlo. Se le pregunta al programa cada poco, y más despacio
 * mientras a ningún bot se le haya dejado el suyo.
 */
function attend(kit: PluginKit): () => void {
	let on = true;
	let bots: string[] = [];
	const unheard = kit.vendebot.bots.watch((all) => (bots = all.map((one) => one.id)));
	const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));
	void (async () => {
		let since: number | undefined;
		let business: string | undefined;
		const known = new Map<string, string>();
		while (on) {
			let wait = 1500;
			try {
				const machine = machineOf(kit);
				if (!business) {
					const kept = await kit.kept.get('perfil');
					if (isBusiness(kept)) business = kept;
				}
				if (document.hidden || !machine || !business || !bots.length) wait = 4000;
				else {
					const by = new Map<string, string>();
					for (const bot of bots) {
						const profile = known.get(bot) ?? (await profileOf(business, bot));
						known.set(bot, profile);
						by.set(profile, bot);
					}
					const said = (await reached(kit, machine.id, { does: 'hands.seen', profiles: [...by.keys()], since })) as { seq?: number; show?: string[]; allowed?: boolean } | null;
					if (!on) return;
					// Un programa de antes no sabe de esto: se le pregunta de tarde en tarde, por si se pone al día.
					if (typeof said?.seq !== 'number') wait = 20_000;
					else {
						for (const profile of said.show ?? []) {
							const bot = by.get(profile);
							if (bot) kit.vendebot.show?.(bot);
						}
						since = said.seq;
						if (!said.allowed) wait = 8000;
					}
				}
			} catch {
				wait = 8000;
			}
			await sleep(wait);
		}
	})();
	return () => {
		on = false;
		unheard();
	};
}

const parts: PluginParts = {
	watch: attend,
	page: (into, kit) => (outside(kit) ? pointed(into, kit) : drawn(into, kit)),
	// Con cada bot, el suyo: se ve junto a su conversación, y para eso pide sitio.
	bot(into, kit, bot) {
		kit.vendebot.room?.(true);
		const undo = drawn(into, kit, bot);
		return () => {
			undo();
			kit.vendebot.room?.(false);
		};
	}
};

export default parts;
