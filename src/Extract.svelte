<script lang="ts">
	import X from '@lucide/svelte/icons/x';
	import { browsing, type Found } from './browsing.svelte.ts';

	// Lo que vende la tienda que se ve: se lo saca el navegador a ella misma, y la persona elige qué pasa a su Catálogo.
	// Nada entra en el catálogo desde aquí: allá se revisa y se añade.
	let { onclose }: { onclose: () => void } = $props();

	let found = $state<Found>();
	let trouble = $state('');
	let chosen = $state<Set<number>>(new Set());
	/** Dicho cuando el Catálogo no está para recibirlos. */
	let unhanded = $state(false);

	async function read() {
		found = undefined;
		trouble = '';
		unhanded = false;
		try {
			const now = await browsing.harvest();
			// Pocos, todos de entrada; muchos, los que la persona marque: a un bot no le cabe un catálogo sin fin.
			chosen = new Set(now.products.length <= 30 ? now.products.map((_, at) => at) : []);
			found = now;
		} catch (wrong) {
			trouble = wrong instanceof Error ? wrong.message : 'No se pudo leer la tienda.';
		}
	}
	void read();

	const sources = { shopify: 'Tienda Shopify', woocommerce: 'Tienda WooCommerce', datos: 'En esta página', nada: '' };
	const host = $derived(found ? new URL(found.site.url).hostname.replace(/^www\./, '') : '');

	function money(price: number): string {
		if (!price) return 'Sin precio';
		try {
			return new Intl.NumberFormat('es', { style: 'currency', currency: found?.currency || 'XXX', maximumFractionDigits: 2 }).format(price).replace('XXX', '').trim();
		} catch {
			return String(price);
		}
	}

	function toggle(at: number) {
		const next = new Set(chosen);
		if (!next.delete(at)) next.add(at);
		chosen = next;
	}
	const all = $derived(!!found?.products.length && chosen.size === found.products.length);

	function hand() {
		if (!found) return;
		const products = found.products.filter((_, at) => chosen.has(at));
		unhanded = !browsing.hand({ site: { name: found.site.name, url: found.site.url }, currency: found.currency, products, info: found.site.info ?? [] });
	}
</script>

<aside class="panel" aria-label="Lo que vende esta tienda">
	<header>
		<div class="min-w-0">
			<h2 class="truncate font-semibold">{found?.site.name || host || 'Extraer productos'}</h2>
			{#if found?.products.length}
				<p class="truncate text-xs text-muted">{sources[found.from]} · {found.products.length}{found.more ? ' o más' : ''} productos{found.site.info?.length ? ` · ${found.site.info.length} datos del negocio` : ''}</p>
			{/if}
		</div>
		<button class="icon-btn" type="button" aria-label="Cerrar" onclick={onclose}><X class="size-4" /></button>
	</header>

	{#if trouble}
		<div class="empty">
			<p role="alert">{trouble}</p>
			<button class="btn" type="button" onclick={read}>Reintentar</button>
		</div>
	{:else if !found}
		<div class="empty" role="status">
			<span class="spinner" aria-hidden="true"></span>
			<p>Leyendo la tienda…</p>
		</div>
	{:else if !found.products.length}
		<div class="empty">
			<p class="font-medium text-ink">No hay productos a la vista</p>
			<p>Abre la tienda o uno de sus productos.</p>
			<button class="btn" type="button" onclick={read}>Leer de nuevo</button>
		</div>
	{:else}
		<label class="row all">
			<input type="checkbox" checked={all} onchange={() => (chosen = new Set(all ? [] : found!.products.map((_, at) => at)))} />
			<span class="flex-1 text-muted">Todos</span>
		</label>
		<ul class="list">
			{#each found.products as product, at (at)}
				<li>
					<label class="row">
						<input type="checkbox" checked={chosen.has(at)} onchange={() => toggle(at)} />
						<!-- Su foto, pequeña: se reconoce antes por ella que por su nombre. -->
						{#if product.image}<img class="thumb" src={product.image} alt="" loading="lazy" referrerpolicy="no-referrer" />{:else}<span class="thumb" aria-hidden="true"></span>{/if}
						<span class="min-w-0 flex-1">
							<span class="block truncate" title={product.name}>{product.name}</span>
							{#if !product.available}<span class="text-xs text-muted">Agotado</span>{/if}
						</span>
						<span class="shrink-0 tabular-nums text-muted">{money(product.price)}</span>
					</label>
				</li>
			{/each}
		</ul>
		<footer>
			{#if unhanded}<p class="text-xs text-problem" role="alert">Enciende el Catálogo en Integraciones para recibirlos.</p>{/if}
			<button class="btn btn-primary w-full justify-center" type="button" disabled={!chosen.size} onclick={hand}>
				{chosen.size ? `Pasar ${chosen.size} al Catálogo` : 'Elige qué pasar al Catálogo'}
			</button>
		</footer>
	{/if}
</aside>

<style>
	.panel {
		display: flex;
		flex-direction: column;
		width: 22rem;
		max-width: 100%;
		min-height: 0;
		border-radius: var(--radius);
		background: var(--surface);
		box-shadow: var(--paper);
		overflow: hidden;
	}

	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		padding: 0.625rem 0.5rem 0.625rem 0.875rem;
		border-bottom: 1px solid var(--color-line);
	}

	.empty {
		display: flex;
		flex: 1;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 0.5rem;
		padding: 1.5rem;
		color: var(--color-muted);
		text-align: center;
	}

	.list {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 0.625rem;
		padding: 0.5rem 0.875rem;
		cursor: pointer;
	}

	.row:hover {
		background: color-mix(in oklab, var(--color-ink) 3%, transparent);
	}

	.all {
		border-bottom: 1px solid var(--color-line);
		font-size: 0.857rem;
	}

	.row input {
		flex: none;
		width: 1rem;
		height: 1rem;
		accent-color: var(--color-ink);
	}

	footer {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		padding: 0.625rem;
		border-top: 1px solid var(--color-line);
	}

	.spinner {
		width: 1.25rem;
		height: 1.25rem;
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
		.spinner {
			animation: none;
		}
	}

	.thumb {
		flex: none;
		width: 2.25rem;
		height: 2.25rem;
		border-radius: var(--round-md);
		background: color-mix(in oklab, var(--color-ink) 6%, transparent);
		object-fit: cover;
	}
</style>
