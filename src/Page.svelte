<script lang="ts">
	import ArrowLeft from '@lucide/svelte/icons/arrow-left';
	import ArrowRight from '@lucide/svelte/icons/arrow-right';
	import Globe from '@lucide/svelte/icons/globe';
	import Plus from '@lucide/svelte/icons/plus';
	import RotateCw from '@lucide/svelte/icons/rotate-cw';
	import ScanSearch from '@lucide/svelte/icons/scan-search';
	import Volume2 from '@lucide/svelte/icons/volume-2';
	import VolumeX from '@lucide/svelte/icons/volume-x';
	import X from '@lucide/svelte/icons/x';
	import { browsing, HEIGHT, WIDTH, type Tab } from './browsing.svelte.ts';
	import Extract from './Extract.svelte';

	// El navegador del negocio, a la vista: su barra, sus pestañas y lo que se ve, que es una imagen de lo que hay en la
	// máquina donde corre. Lo que la persona hace sobre ella (ratón, rueda, teclas, pegar) se le dice a él.

	// `compact`: junto a la conversación de un bot, donde el sitio es del panel y no de la página.
	// `bare`: sin barra ni pestañas, para quien lo enseña fijo en un sitio (el plugin WhatsApp, en WhatsApp Web).
	let { compact = false, bare = false }: { compact?: boolean; bare?: boolean } = $props();

	const active = $derived(browsing.tabs.find((tab) => tab.active));
	const loading = $derived(active?.loading ?? false);
	/** Si está a la vista lo que vende la tienda que se ve. */
	let extracting = $state(false);

	/** Una dirección, como se enseña en la barra: nada, en una pestaña en blanco. */
	const address = (url: string | undefined) => (!url || url.startsWith('about:') ? '' : url);
	/** Cómo se llama una pestaña: su título, o su sitio mientras no lo tiene. */
	function named(tab: Tab): string {
		if (tab.title && !tab.title.startsWith('about:')) return tab.title;
		try {
			return new URL(tab.url).hostname || 'Nueva pestaña';
		} catch {
			return 'Nueva pestaña';
		}
	}

	// La barra: enseña dónde está la pestaña, menos mientras la persona escribe en ella.
	let typed = $state('');
	let editing = $state(false);
	let bar = $state<HTMLInputElement>();
	let view = $state<HTMLElement>();
	let whole = $state<HTMLElement>();
	// En el de un bot, el control va con dónde se pulsa: dentro del navegador lo toma la persona (lo que se ve, su barra,
	// sus pestañas), y fuera se lo devuelve a su bot. Los botones que lo dicen hacen lo suyo y no cuentan.
	$effect(() => {
		if (!browsing.owned) return;
		const pressed = (event: PointerEvent) => {
			const path = event.composedPath();
			if (path.some((one) => one instanceof Element && one.classList.contains('control'))) return;
			browsing.hold(!!whole && path.includes(whole));
		};
		window.addEventListener('pointerdown', pressed, true);
		return () => window.removeEventListener('pointerdown', pressed, true);
	});
	// Quien tiene el teclado mientras se maneja la página: un campo que no se ve. Lo que una tecla escribe se dice como
	// tecla; lo que llega escrito de otro modo (una tilde compuesta, un teclado de móvil, un dictado), como texto.
	let keys = $state<HTMLTextAreaElement>();

	function go(event: SubmitEvent) {
		event.preventDefault();
		const to = typed.trim();
		if (!to) return;
		editing = false;
		void browsing.go(to);
		keys?.focus({ preventScroll: true });
	}

	// Una pestaña en blanco pide una dirección: la barra se toma sola.
	$effect(() => {
		if (browsing.standing === 'open' && active && !address(active.url) && !loading) bar?.focus();
	});

	/** Dónde cae en la página lo que se señala sobre su imagen. */
	function at(event: MouseEvent) {
		const box = view!.getBoundingClientRect();
		return { x: ((event.clientX - box.left) / box.width) * WIDTH, y: ((event.clientY - box.top) / box.height) * HEIGHT };
	}
	/** Las teclas que acompañan, como el navegador las cuenta: Alt, Control, Meta, Mayúsculas. */
	const mods = (event: MouseEvent | KeyboardEvent) => (event.altKey ? 1 : 0) | (event.ctrlKey ? 2 : 0) | (event.metaKey ? 4 : 0) | (event.shiftKey ? 8 : 0);

	// Cuántas veces seguidas se pulsó en el mismo sitio: dos selecciona una palabra, tres una línea. Se cuenta aquí,
	// porque quien avisa del puntero no lo dice.
	let pressed = { at: 0, x: 0, y: 0, times: 0 };
	function times(event: PointerEvent): number {
		const again = event.timeStamp - pressed.at < 450 && Math.hypot(event.clientX - pressed.x, event.clientY - pressed.y) < 6;
		pressed = { at: event.timeStamp, x: event.clientX, y: event.clientY, times: again ? (pressed.times % 3) + 1 : 1 };
		return pressed.times;
	}

	function pointed(event: PointerEvent, kind: 'down' | 'up') {
		if (kind === 'down') {
			// En el de un bot, pulsar sobre lo que se ve es tomar el control: lo pulsado ya va a la página.
			browsing.hold(true);
			// El teclado se queda en su campo, también al pulsar sobre la imagen.
			event.preventDefault();
			keys?.focus({ preventScroll: true });
			view?.setPointerCapture(event.pointerId);
		}
		browsing.act({ t: kind, ...at(event), button: event.button, buttons: event.buttons, clicks: kind === 'down' ? times(event) : pressed.times || 1, mods: mods(event) });
	}

	async function copied() {
		const text = await browsing.selected();
		if (text) await navigator.clipboard?.writeText(text).catch(() => {});
	}

	function keyed(event: KeyboardEvent, down: boolean) {
		// Lo que se está componiendo llega luego, ya escrito (`written`).
		if (event.isComposing || event.key === 'Dead' || event.key === 'Process' || event.key === 'Unidentified') return;
		const command = event.ctrlKey || event.metaKey;
		const graph = event.getModifierState('AltGraph');
		const letter = event.key.toLowerCase();
		// Pegar llega por su propio aviso, con lo que hay en el portapapeles de la persona.
		if (command && !graph && letter === 'v') return;
		event.preventDefault();
		// Copiar: lo seleccionado allá, al portapapeles de aquí.
		if (down && command && !graph && (letter === 'c' || letter === 'x')) void copied();
		// Lo que una tecla escribe: su letra, salvo que acompañe a una orden.
		const text = down && (!command || graph) ? (event.key.length === 1 ? event.key : event.key === 'Enter' ? '\r' : undefined) : undefined;
		browsing.act({ t: 'key', down, key: event.key, code: event.code, vk: event.keyCode, text, mods: graph ? (event.shiftKey ? 8 : 0) : mods(event), repeat: event.repeat });
	}

	/** Lo que llegó escrito al campo sin pasar por una tecla. */
	function written(event: Event & { currentTarget: HTMLTextAreaElement; isComposing?: boolean }) {
		if (event.isComposing) return;
		const text = event.currentTarget.value;
		event.currentTarget.value = '';
		if (text) browsing.act({ t: 'text', text });
	}

	function pasted(event: ClipboardEvent) {
		event.preventDefault();
		const text = event.clipboardData?.getData('text/plain');
		if (text) browsing.act({ t: 'text', text });
	}

	// La rueda mueve la página de allá, y no esta: hay que poder impedirlo, y eso se pide al escuchar.
	$effect(() => {
		const box = view;
		if (!box) return;
		const turned = (event: WheelEvent) => {
			event.preventDefault();
			const step = event.deltaMode === 1 ? 32 : event.deltaMode === 2 ? HEIGHT : 1;
			browsing.act({ t: 'wheel', ...at(event), dx: event.deltaX * step, dy: event.deltaY * step, mods: mods(event) });
		};
		box.addEventListener('wheel', turned, { passive: false });
		return () => box.removeEventListener('wheel', turned);
	});
</script>

<div class="browser" class:compact bind:this={whole}>
	{#if !bare}
	<div class="chrome">
		<div class="bar">
			<button class="icon-btn" type="button" aria-label="Atrás" disabled={browsing.standing !== 'open'} onclick={() => browsing.nav('back')}><ArrowLeft class="size-4" /></button>
			<button class="icon-btn" type="button" aria-label="Adelante" disabled={browsing.standing !== 'open'} onclick={() => browsing.nav('forward')}><ArrowRight class="size-4" /></button>
			<button class="icon-btn" type="button" aria-label={loading ? 'Parar' : 'Recargar'} disabled={browsing.standing !== 'open'} onclick={() => browsing.nav(loading ? 'stop' : 'reload')}>
				{#if loading}<X class="size-4" />{:else}<RotateCw class="size-4" />{/if}
			</button>
			<form class="address" onsubmit={go}>
				<Globe class="size-3.5 shrink-0 text-muted" />
				<input
					bind:this={bar}
					type="text"
					inputmode="url"
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					aria-label="Dirección"
					placeholder="Escribe una dirección o busca"
					disabled={browsing.standing !== 'open'}
					value={editing ? typed : address(active?.url)}
					oninput={(event) => (typed = event.currentTarget.value)}
					onfocus={(event) => {
						typed = address(active?.url);
						editing = true;
						event.currentTarget.select();
					}}
					onblur={() => (editing = false)}
				/>
			</form>
			{#if browsing.local}
				<!-- Lo que suena sale por los altavoces del equipo en que corre: solo se ofrece a quien está en él. -->
				<button
					class="icon-btn"
					type="button"
					aria-pressed={browsing.sound}
					aria-label={browsing.sound ? 'Silenciar' : 'Activar el sonido'}
					title={browsing.sound ? 'Silenciar' : 'Activar el sonido: sale por los altavoces de este equipo'}
					disabled={browsing.standing !== 'open'}
					onclick={() => browsing.hear(!browsing.sound)}
				>
					{#if browsing.sound}<Volume2 class="size-4" />{:else}<VolumeX class="size-4" />{/if}
				</button>
			{/if}
			<button class="btn btn-ghost" type="button" aria-pressed={extracting} aria-label="Extraer lo que vende esta tienda" title="Extraer lo que vende esta tienda" disabled={browsing.standing !== 'open' || !address(active?.url)} onclick={() => (extracting = !extracting)}>
				<ScanSearch class="size-4" /> <span class="extract-name">Extraer</span>
			</button>
			<button class="icon-btn" type="button" aria-label="Nueva pestaña" disabled={browsing.standing !== 'open'} onclick={() => browsing.open()}><Plus class="size-4" /></button>
		</div>
		{#if browsing.tabs.length > 1}
			<div class="tabs" role="tablist" aria-label="Pestañas">
				{#each browsing.tabs as tab (tab.id)}
					<div class="tab" data-active={tab.active}>
						<button type="button" role="tab" aria-selected={tab.active} class="tab-name" title={named(tab)} onclick={() => browsing.select(tab.id)}>{named(tab)}</button>
						<button type="button" class="tab-shut" aria-label="Cerrar {named(tab)}" onclick={() => browsing.shut(tab.id)}><X class="size-3" /></button>
					</div>
				{/each}
			</div>
		{/if}
		<div class="progress" data-on={loading}></div>
	</div>
	{/if}

	{#if browsing.note}<p class="note" role="status">{browsing.note}</p>{/if}

	<div class="work">
	<div class="stage" class:owned={browsing.owned} style:--bot={browsing.tint ?? 'var(--color-ink)'}>
		{#if browsing.standing === 'open' && browsing.image}
			<div class="screen" class:held={browsing.owned && browsing.held}>
			<!-- svelte-ignore a11y_no_static_element_interactions -->
			<div
				bind:this={view}
				class="view"
				onpointerdown={(event) => pointed(event, 'down')}
				onpointerup={(event) => pointed(event, 'up')}
				onpointermove={(event) => browsing.act({ t: 'move', ...at(event), buttons: event.buttons, mods: mods(event) })}
				oncontextmenu={(event) => event.preventDefault()}
			>
				<img src={browsing.image} alt="" draggable="false" width={WIDTH} height={HEIGHT} />
				<textarea
					bind:this={keys}
					class="keys"
					aria-label="La página abierta en el navegador: lo que escribas va a ella"
					autocomplete="off"
					autocapitalize="off"
					spellcheck="false"
					onkeydown={(event) => keyed(event, true)}
					onkeyup={(event) => keyed(event, false)}
					oninput={written}
					oncompositionend={written}
					onpaste={pasted}
				></textarea>
			</div>
			<!-- Quien tiene el control, dicho en el color de su bot: un borde que se dibuja al tomarlo, y una luz que lo recorre. -->
			{#if browsing.owned && browsing.held}<span class="ring" aria-hidden="true"><span class="ring-line"></span></span>{/if}
			<!-- Su equipo dejó de contestar hace un momento: lo que se ve es lo último, mientras se insiste. -->
			{#if browsing.stalled}<p class="stalled" role="status"><span class="spinner" aria-hidden="true"></span>Reconectando con {browsing.machine ?? 'tu equipo'}…</p>{/if}
			</div>
			{#if browsing.owned}
				<div class="control" data-held={browsing.held} role="status">
					{#if browsing.held}
						<span>Tienes el control</span>
						<button class="control-btn" type="button" onclick={() => browsing.hold(false)}>Devolver el control</button>
					{:else}
						<span class="control-who">
							<span class="control-dot" data-live={browsing.handled} aria-hidden="true"></span>
							<span class="control-name">{browsing.botName ?? 'El bot'} {browsing.handled ? 'lo está usando' : 'tiene el control'}</span>
						</span>
						<button class="control-btn" type="button" onclick={() => browsing.hold(true)}>Tomar el control</button>
					{/if}
				</div>
			{/if}
		{:else}
			<div class="waiting" role="status">
				{#if browsing.standing === 'machineless'}
					<p class="lead">Ningún equipo tuyo contesta</p>
					<p>El navegador corre en un equipo con el motor de botzcore encendido.</p>
				{:else if browsing.standing === 'browserless'}
					<p class="lead">Falta Chrome o Edge</p>
					<p>Instala uno en {browsing.machine ?? 'tu equipo'} y el navegador se abre solo.</p>
				{:else if browsing.standing === 'wrong'}
					<p class="lead">El navegador no se abrió</p>
					<p>{browsing.trouble}</p>
					<p class="again">Se vuelve a intentar solo.</p>
				{:else}
					<span class="spinner" aria-hidden="true"></span>
					<p>Abriendo el navegador{browsing.machine ? ` en ${browsing.machine}` : ''}…</p>
				{/if}
			</div>
		{/if}
	</div>
	{#if extracting && browsing.standing === 'open'}
		<!-- Otra tienda, otra lectura. -->
		{#key active?.id}<Extract onclose={() => (extracting = false)} />{/key}
	{/if}
	</div>
</div>

<style>
	.browser {
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
		height: 100%;
		min-height: 24rem;
		padding: 0.75rem 1rem 1rem;
	}

	/* La barra y las pestañas: una sola pieza, apoyada sobre la página. */
	.browser.compact {
		min-height: 0;
		padding: 0 0.5rem 0.5rem;
		gap: 0.375rem;
	}

	.chrome {
		position: relative;
		flex: none;
		border-radius: var(--radius);
		background: var(--surface);
		box-shadow: var(--paper);
		overflow: hidden;
	}

	.bar {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		padding: 0.375rem;
	}

	.address {
		display: flex;
		flex: 1;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
		height: 2rem;
		margin-inline: 0.25rem;
		padding-inline: 0.75rem;
		border-radius: 999px;
		background: color-mix(in oklab, var(--color-ink) 5%, transparent);
		transition:
			background-color 160ms var(--ease-fluid),
			box-shadow 160ms var(--ease-fluid);
	}

	.address:focus-within {
		background: var(--color-card);
		box-shadow: inset 0 0 0 1.5px var(--color-ink);
	}

	.address input {
		flex: 1;
		min-width: 0;
		border: 0;
		outline: 0;
		background: transparent;
		color: inherit;
		font: inherit;
		text-overflow: ellipsis;
	}

	.address input::placeholder {
		color: var(--color-muted);
	}

	.tabs {
		display: flex;
		gap: 0.25rem;
		padding: 0 0.375rem 0.375rem;
		overflow-x: auto;
		scrollbar-width: none;
	}

	.tab {
		display: flex;
		align-items: center;
		min-width: 0;
		max-width: 14rem;
		height: 1.75rem;
		border-radius: var(--round-md);
		color: var(--color-muted);
		transition: background-color 160ms var(--ease-fluid);
	}

	.tab:hover {
		background: color-mix(in oklab, var(--color-ink) 4%, transparent);
	}

	.tab[data-active='true'] {
		background: color-mix(in oklab, var(--color-ink) 8%, transparent);
		color: var(--color-ink);
	}

	.tab-name {
		min-width: 0;
		padding-inline: 0.625rem 0.25rem;
		height: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 0.857rem;
		cursor: pointer;
	}

	.tab-shut {
		display: grid;
		flex: none;
		place-items: center;
		width: 1.25rem;
		height: 1.25rem;
		margin-right: 0.25rem;
		border-radius: 50%;
		cursor: pointer;
	}

	.tab-shut:hover {
		background: color-mix(in oklab, var(--color-ink) 12%, transparent);
		color: var(--color-ink);
	}

	.tab-name:focus-visible,
	.tab-shut:focus-visible {
		outline: 2px solid var(--color-ink);
		outline-offset: -2px;
	}

	/* Que algo carga: una línea que recorre el canto de la barra. */
	.progress {
		position: absolute;
		inset: auto 0 0;
		height: 2px;
		opacity: 0;
		background: linear-gradient(90deg, transparent, var(--color-ink) 50%, transparent) 0 0 / 40% 100% no-repeat;
		transition: opacity 200ms var(--ease-fluid);
	}

	.progress[data-on='true'] {
		opacity: 0.7;
		animation: run 1.1s linear infinite;
	}

	@keyframes run {
		from {
			background-position: -70% 0;
		}
		to {
			background-position: 170% 0;
		}
	}

	/* Junto a un bot el sitio es del panel: la barra va directa sobre él, sin ser otra tarjeta dentro de la suya. */
	.browser.compact .chrome {
		border-radius: 0;
		background: transparent;
		box-shadow: none;
		overflow: visible;
		container-type: inline-size;
	}

	.browser.compact .bar {
		padding: 0;
	}

	/* Estrecha, cada cosa se queda en su icono: lo que es lo dice al pasar por encima. */
	@container (max-width: 38rem) {
		.extract-name {
			display: none;
		}
	}

	/* Muy estrecha, la dirección va antes que lo que menos se usa. */
	@container (max-width: 26rem) {
		.bar :global([aria-label='Adelante']),
		.bar :global([aria-label='Nueva pestaña']) {
			display: none;
		}
	}

	.note {
		flex: none;
		padding: 0.5rem 0.75rem;
		border-radius: var(--round-md);
		background: var(--color-warn-soft);
		color: var(--color-ink);
		font-size: 0.929rem;
	}

	/* Lo que se ve cabe entero en el sitio que hay, con la forma de la página de allá. */
	.work {
		display: flex;
		flex: 1;
		gap: 0.75rem;
		min-height: 0;
	}

	.stage {
		display: flex;
		flex: 1;
		flex-direction: column;
		align-items: center;
		min-width: 0;
		min-height: 0;
		container-type: size;
	}

	/* Bajo el de un bot va quién tiene el control: lo que se ve le deja su alto. */
	.stage.owned {
		--under: 2.5rem;
	}

	.screen {
		position: relative;
		flex: none;
		width: min(100cqw, calc((100cqh - var(--under, 0rem)) * 1.6));
		aspect-ratio: 16 / 10;
	}

	/*
	 * El borde de quien tiene el control, en el color de su bot. Se dibuja desde abajo, donde está dicho quién lo
	 * tiene, y sube por los dos lados hasta cerrarse arriba; después lo recorren dos luces, despacio y sin parar.
	 */
	.ring {
		position: absolute;
		inset: -3px;
		border-radius: calc(var(--round-md) + 3px);
		pointer-events: none;
		mask-image: conic-gradient(from 180deg, #000 calc(var(--nvg-drawn) * 180deg), transparent 0, transparent calc(360deg - var(--nvg-drawn) * 180deg), #000 0);
		animation: draw 720ms cubic-bezier(0.16, 1, 0.3, 1) both;
	}

	.ring-line {
		position: absolute;
		inset: 0;
		padding: 3px;
		border-radius: inherit;
		background: conic-gradient(
			from var(--nvg-turn),
			var(--bot) 0turn,
			color-mix(in oklab, var(--bot) 40%, white) 0.07turn,
			var(--bot) 0.16turn,
			var(--bot) 0.5turn,
			color-mix(in oklab, var(--bot) 40%, white) 0.57turn,
			var(--bot) 0.66turn,
			var(--bot) 1turn
		);
		mask:
			linear-gradient(#000 0 0) content-box exclude,
			linear-gradient(#000 0 0);
		animation: travel 8s linear infinite;
	}

	@keyframes draw {
		from {
			--nvg-drawn: 0;
		}
		to {
			--nvg-drawn: 1;
		}
	}

	@keyframes travel {
		to {
			--nvg-turn: 1turn;
		}
	}

	/* Quién tiene el control, bajo lo que se ve. Del bot, una línea tenue; de la persona, una pestaña que cuelga del borde. */
	.control {
		display: flex;
		flex: none;
		align-items: center;
		gap: 0.5rem;
		max-width: 100%;
		height: 2rem;
		margin-top: 0.375rem;
		padding: 0 0.25rem 0 0.75rem;
		border-radius: 999px;
		background: color-mix(in oklab, var(--color-ink) 5%, transparent);
		color: var(--color-muted);
		font-size: 0.929rem;
		white-space: nowrap;
	}

	.control[data-held='true'] {
		height: 2.125rem;
		margin-top: 0;
		padding-bottom: 0.125rem;
		border: 3px solid var(--bot);
		border-top: 0;
		border-radius: 0 0 1rem 1rem;
		background: var(--color-card);
		color: var(--color-ink);
		font-weight: 500;
		animation: hang 320ms cubic-bezier(0.16, 1, 0.3, 1) both;
	}

	@keyframes hang {
		from {
			clip-path: inset(0 0 100% 0);
			translate: 0 -0.5rem;
		}
		to {
			clip-path: inset(0);
			translate: 0;
		}
	}

	.control-who {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
	}

	.control-name {
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.control-dot {
		flex: none;
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
		background: var(--bot);
	}

	.control-dot[data-live='true'] {
		animation: live 1.2s ease-in-out infinite;
	}

	@keyframes live {
		50% {
			opacity: 0.3;
		}
	}

	.control-btn {
		flex: none;
		height: 1.5rem;
		padding-inline: 0.625rem;
		border-radius: 999px;
		background: color-mix(in oklab, var(--color-ink) 10%, transparent);
		color: var(--color-ink);
		font-weight: 500;
		cursor: pointer;
		transition: background-color 160ms var(--ease-fluid);
	}

	.control-btn:hover {
		background: color-mix(in oklab, var(--color-ink) 16%, transparent);
	}

	.control-btn:focus-visible {
		outline: 2px solid var(--color-ink);
		outline-offset: 2px;
	}

	@media (prefers-reduced-motion: reduce) {
		.ring,
		.ring-line,
		.control[data-held='true'],
		.control-dot[data-live='true'] {
			animation: none;
		}
	}

	.view {
		width: 100%;
		height: 100%;
		border-radius: var(--round-md);
		background: #fff;
		box-shadow: var(--paper);
		overflow: hidden;
		outline: 0;
		touch-action: none;
		user-select: none;
		cursor: default;
	}

	.view {
		position: relative;
	}

	/* Con el control en la mano, el borde del bot ya dice que lo que se escriba va a la página. */
	.screen.held .view:focus-within {
		box-shadow: var(--paper);
	}

	/* Con el teclado: lo que se escriba va a la página de allá. */
	.view:focus-within {
		box-shadow:
			var(--paper),
			0 0 0 2px var(--color-ink);
	}

	.keys {
		position: absolute;
		inset: 0 auto auto 0;
		width: 1px;
		height: 1px;
		padding: 0;
		border: 0;
		outline: 0;
		opacity: 0;
		resize: none;
		pointer-events: none;
	}

	.view img {
		display: block;
		width: 100%;
		height: 100%;
		pointer-events: none;
	}

	.waiting {
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 0.375rem;
		width: min(100cqw, 100cqh * 1.6);
		aspect-ratio: 16 / 10;
		padding: 1.5rem;
		border-radius: var(--round-md);
		border: 1.5px dashed var(--color-line-strong);
		color: var(--color-muted);
		text-align: center;
	}

	.lead {
		color: var(--color-ink);
		font-weight: 600;
	}
	.again {
		margin-top: 0.375rem;
		font-size: 0.857rem;
	}
	/* Sobre lo último que se vio, arriba y al centro: dice que se insiste, sin tapar la página. */
	.stalled {
		position: absolute;
		top: 0.75rem;
		left: 50%;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.375rem 0.75rem;
		border-radius: 999px;
		background: var(--color-card);
		color: var(--color-ink);
		font-size: 0.857rem;
		box-shadow: 0 1px 2px rgb(0 0 0 / 0.16), 0 4px 12px rgb(0 0 0 / 0.12);
		transform: translateX(-50%);
		pointer-events: none;
		white-space: nowrap;
	}
	.stalled .spinner {
		width: 0.857rem;
		height: 0.857rem;
		margin-bottom: 0;
		border-width: 1.5px;
	}

	.spinner {
		width: 1.25rem;
		height: 1.25rem;
		margin-bottom: 0.5rem;
		border: 2px solid var(--color-line-strong);
		border-top-color: var(--color-ink);
		border-radius: 50%;
		animation: spin 0.8s linear infinite;
	}

	@keyframes spin {
		to {
			rotate: 1turn;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.progress[data-on='true'],
		.spinner {
			animation: none;
		}
	}
</style>
