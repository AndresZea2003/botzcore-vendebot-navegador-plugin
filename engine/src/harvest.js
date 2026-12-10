(async () => {
	// Lo que vende la tienda que se ve, sacado de ella misma, dentro de su página: de lo que su plataforma da a quien lo
	// pide (Shopify y WooCommerce publican su catálogo), o si no de lo que la página declara con datos estructurados.
	// Nada se cambia en ella, y solo se le pide a su propio sitio.
	const most = 300;
	const cap = (text, room) => {
		text = String(text ?? '')
			.replace(/\s+/g, ' ')
			.trim();
		return text.length > room ? `${text.slice(0, room - 1).trimEnd()}…` : text;
	};
	/** El texto de un trozo de HTML, sin que nada de él llegue a correr. */
	const plain = (html, room) => cap(new DOMParser().parseFromString(String(html ?? ''), 'text/html').body.textContent, room);
	const abs = (href) => {
		try {
			const url = new URL(href, location.href);
			return /^https?:$/.test(url.protocol) ? url.href : null;
		} catch {
			return null;
		}
	};
	const asked = async (path) => {
		try {
			const answered = await fetch(path, { headers: { accept: 'application/json' }, credentials: 'omit' });
			if (!answered.ok || !(answered.headers.get('content-type') ?? '').includes('json')) return undefined;
			return await answered.json();
		} catch {
			return undefined;
		}
	};
	const meta = (name) => document.querySelector(`meta[property="${name}"], meta[name="${name}"]`)?.getAttribute('content') ?? '';

	const products = [];
	let from = 'nada';
	let more = false;
	let currency = meta('og:price:currency') || meta('product:price:currency') || '';

	// Shopify: /products.json, de 250 en 250. Lo que se ve, si es una colección o un producto; si no, la tienda entera.
	const [, kind, handle] = location.pathname.match(/\/(collections|products)\/([^/?#]+)/) ?? [];
	const shelf = kind === 'collections' && handle !== 'all' ? `/collections/${handle}` : '';
	const single = kind === 'products' ? (await asked(`/products/${handle}.json`))?.product : undefined;
	for (let page = 1; page <= 2 && products.length < most; page++) {
		const list = single ? (page === 1 ? [{ ...single, variants: (single.variants ?? []).map((variant) => ({ ...variant, available: variant.available ?? true })) }] : []) : (await asked(`${shelf}/products.json?limit=250&page=${page}`))?.products;
		if (!Array.isArray(list) || !list.length) break;
		from = 'shopify';
		for (const one of list) {
			const variants = Array.isArray(one.variants) ? one.variants : [];
			products.push({
				name: cap(one.title, 120),
				price: Number(variants[0]?.price) || 0,
				details: plain(one.body_html, 280),
				variants: variants.length > 1 ? cap(variants.map((variant) => variant.title).join(', '), 160) : '',
				image: one.images?.[0]?.src ?? null,
				url: abs(`/products/${one.handle}`),
				available: variants.length ? variants.some((variant) => variant.available !== false) : true
			});
		}
		if (list.length < 250) break;
		more = page === 2;
	}
	if (from === 'shopify') currency ||= globalThis.Shopify?.currency?.active ?? '';

	// WooCommerce: su API de tienda, de 100 en 100.
	if (!products.length) {
		for (let page = 1; page <= 3; page++) {
			const list = await asked(`/wp-json/wc/store/v1/products?per_page=100&page=${page}`);
			if (!Array.isArray(list) || !list.length) break;
			from = 'woocommerce';
			for (const one of list) {
				const minor = Number(one.prices?.currency_minor_unit) || 0;
				currency ||= one.prices?.currency_code ?? '';
				products.push({
					name: plain(one.name, 120),
					price: (Number(one.prices?.price) || 0) / 10 ** minor,
					details: plain(one.short_description || one.description, 280),
					variants: '',
					image: one.images?.[0]?.src ?? null,
					url: abs(one.permalink),
					available: one.is_in_stock !== false
				});
			}
			if (list.length < 100) break;
			more = page === 3;
		}
	}

	// Lo que la página declara (schema.org): un producto, o una lista de ellos.
	const said = [];
	for (const one of document.querySelectorAll('script[type="application/ld+json"]')) {
		try {
			said.push(JSON.parse(one.textContent));
		} catch {}
	}
	const typed = (thing, type) => [thing?.['@type']].flat().includes(type);
	const things = [];
	const walk = (thing, depth = 0) => {
		if (!thing || typeof thing !== 'object' || depth > 6) return;
		if (Array.isArray(thing)) return thing.forEach((one) => walk(one, depth + 1));
		things.push(thing);
		for (const key of ['@graph', 'itemListElement', 'item', 'mainEntity', 'hasVariant']) walk(thing[key], depth + 1);
	};
	walk(said);
	if (!products.length) {
		for (const one of things.filter((thing) => typed(thing, 'Product') && thing.name)) {
			const offer = [one.offers].flat()[0] ?? {};
			const image = [one.image].flat()[0];
			currency ||= offer.priceCurrency ?? '';
			products.push({
				name: cap(one.name, 120),
				price: Number(offer.price ?? offer.lowPrice) || 0,
				details: plain(one.description, 280),
				variants: '',
				image: abs(typeof image === 'string' ? image : image?.url) ?? null,
				url: abs(one.url ?? offer.url ?? location.href),
				available: !/OutOfStock|SoldOut|Discontinued/i.test(String(offer.availability ?? ''))
			});
		}
		if (products.length) from = 'datos';
	}

	// Cada página de producto dice más que una lista: una lista suele traer pocos, y de cada uno poco (ni sus fotos ni
	// sus medidas con su precio). Se va a la de cada uno que la lista nombra, y a las que enlaza la página con la misma
	// forma de dirección, y de cada una se toma lo que declara. Unas pocas a la vez, y hasta donde dé el tiempo.
	const collect = (thing, into, depth = 0) => {
		if (!thing || typeof thing !== 'object' || depth > 6) return;
		if (Array.isArray(thing)) return thing.forEach((one) => collect(one, into, depth + 1));
		into.push(thing);
		for (const key of ['@graph', 'itemListElement', 'item', 'mainEntity', 'hasVariant']) collect(thing[key], into, depth + 1);
	};
	const pesos = (price) => `$${Math.round(price).toLocaleString('es-CO')}`;
	/** Un producto, de lo que una página declara de él: con cada medida o variante que tenga precio propio, y sus fotos. */
	const shaped = (one, at) => {
		const offers = [one.offers]
			.flat()
			.filter(Boolean)
			.flatMap((offer) => (offer.offers ? [offer, ...[offer.offers].flat()] : [offer]));
		const variants = [one.hasVariant].flat().filter(Boolean);
		const priced = [
			...offers.map((offer) => ({ name: offer.name ?? offer.description ?? '', price: Number(offer.price ?? offer.lowPrice) || 0, out: /OutOfStock|SoldOut|Discontinued/i.test(String(offer.availability ?? '')) })),
			...variants.map((variant) => ({ name: variant.name ?? variant.size ?? '', price: Number([variant.offers].flat()[0]?.price) || 0, out: false }))
		].filter((offer) => offer.price > 0);
		const named = priced.filter((offer) => offer.name && offer.name !== one.name);
		const seen = new Set();
		const each = named.filter((offer) => !seen.has(offer.name) && seen.add(offer.name)).slice(0, 14);
		const images = [one.image]
			.flat()
			.map((image) => abs(typeof image === 'string' ? image : image?.url ?? image?.contentUrl))
			.filter(Boolean);
		currency ||= offers.find((offer) => offer.priceCurrency)?.priceCurrency ?? '';
		return {
			name: cap(one.name, 120),
			price: priced.length ? Math.min(...priced.map((offer) => offer.price)) : 0,
			details: plain(one.description, 280),
			variants: each.map((offer) => `${cap(offer.name, 44)}: ${pesos(offer.price)}`).join('; '),
			image: images[0] ?? null,
			images: [...new Set(images)].slice(0, 8),
			url: abs(one.url ?? at ?? location.href),
			available: !priced.length || priced.some((offer) => !offer.out)
		};
	};
	// Lo que una página lleva dentro para pintarse, además de lo que declara: los datos con que arma su selector de
	// medidas y su galería (las «islas» de Astro, lo que Next deja en la página, cualquier JSON suelto). De ahí salen
	// el precio de cada medida, que solo se ve al pulsarla, y todas sus fotos.
	const astro = (value) => {
		if (Array.isArray(value) && value.length === 2 && typeof value[0] === 'number') {
			const [kind, said] = value;
			if (kind === 1 && Array.isArray(said)) return said.map(astro);
			return astro(said);
		}
		if (value && typeof value === 'object' && !Array.isArray(value)) return Object.fromEntries(Object.entries(value).map(([key, one]) => [key, astro(one)]));
		return value;
	};
	const inside = (page) => {
		const all = [];
		for (const island of page.querySelectorAll('astro-island[props]')) {
			try {
				all.push(astro(JSON.parse(island.getAttribute('props'))));
			} catch {}
		}
		for (const script of page.querySelectorAll('script#__NEXT_DATA__, script[type="application/json"]')) {
			try {
				if (script.textContent.length < 400_000) all.push(JSON.parse(script.textContent));
			} catch {}
		}
		return all;
	};
	const pictured = /\.(webp|jpe?g|png|avif)(\?[^"'\s]*)?$/i;
	const labelOf = (one) => [one.label, one.size, one.medida, one.talla, one.name, one.title].find((said) => typeof said === 'string' && said.trim());
	/** De esos datos: las medidas o variantes con su precio, las fotos, y lo que sirve para vender (garantía, colores, lo que incluye). */
	const mined = (all) => {
		let variants = [];
		const images = [];
		const facts = {};
		const walk = (value, key, depth) => {
			if (depth > 9 || value === null) return;
			if (typeof value === 'string') {
				if (/image|foto|photo|gallery|galeria|src|picture/i.test(key) && pictured.test(value) && !/logo|icon|favicon|sprite/i.test(value)) {
					const at = abs(value);
					if (at && !images.includes(at)) images.push(at);
				}
				if (/^(warranty|garantia|garantía)$/i.test(key) && value.length < 80) facts.warranty ??= value;
				return;
			}
			if (Array.isArray(value)) {
				const priced = value.filter((one) => one && typeof one === 'object' && Number(one.price ?? one.precio) > 0 && labelOf(one));
				if (priced.length >= 2 && priced.length > variants.length && priced.length <= 40) variants = priced.map((one) => ({ name: labelOf(one).trim(), price: Number(one.price ?? one.precio) }));
				if (/^(colors|colores)$/i.test(key)) facts.colors ??= value.map((one) => (typeof one === 'string' ? one : one?.name)).filter((one) => typeof one === 'string').slice(0, 12);
				if (/^(features|caracteristicas|características|includes|incluye)$/i.test(key) && value.every((one) => typeof one === 'string')) facts.features ??= value.slice(0, 8);
				value.forEach((one) => walk(one, key, depth + 1));
				return;
			}
			if (typeof value === 'object') for (const [name, one] of Object.entries(value)) walk(one, name, depth + 1);
		};
		for (const one of all) walk(one, '', 0);
		return { variants, images, facts };
	};
	/** Un producto, con lo que su página lleva dentro además de lo que declara. */
	const enriched = (product, page) => {
		const { variants, images, facts } = mined(inside(page));
		const more = [];
		if (facts.warranty && !/garant/i.test(product.details)) more.push(`Garantía: ${facts.warranty}`);
		if (facts.features?.length) more.push(`Incluye: ${facts.features.join(', ')}`);
		if (facts.colors?.length) more.push(`Colores: ${facts.colors.join(', ')}`);
		const all = [...new Set([...(product.images ?? []), ...images])].slice(0, 8);
		return {
			...product,
			...(variants.length && !product.variants ? { variants: variants.slice(0, 16).map((one) => `${cap(one.name, 44)}: ${pesos(one.price)}`).join('; '), price: Math.min(...variants.map((one) => one.price)) } : {}),
			details: cap([product.details, ...more].filter(Boolean).join('. '), 600),
			image: all[0] ?? product.image,
			images: all
		};
	};
	const within = (href) => {
		try {
			const url = new URL(href, location.href);
			return url.origin === location.origin ? url : null;
		} catch {
			return null;
		}
	};
	const home = `${location.origin}/`;
	const told = [];
	if (from === 'datos' || !products.length) {
		const pages = new Set();
		for (const one of products) {
			const url = one.url && within(one.url);
			if (url && url.pathname !== '/' && url.pathname !== location.pathname) pages.add(url.origin + url.pathname);
		}
		// Cómo empiezan las direcciones de sus productos: las que la página enlaza y empiezan igual, también lo son.
		const starts = new Map();
		for (const href of pages) {
			const first = new URL(href).pathname.split('/')[1];
			starts.set(first, (starts.get(first) ?? 0) + 1);
		}
		const usual = /^(productos?|products?|tienda|shop|store|catalogo|item|p)$/i;
		for (const one of document.querySelectorAll('a[href]')) {
			const url = within(one.getAttribute('href') || '');
			const parts = url?.pathname.split('/').filter(Boolean) ?? [];
			if (parts.length >= 2 && ((starts.get(parts[0]) ?? 0) >= 2 || usual.test(parts[0]))) pages.add(url.origin + url.pathname);
		}
		const all = [...pages].slice(0, 60);
		const until = Date.now() + 25_000;
		const found = new Map();
		let next = 0;
		const go = async () => {
			while (next < all.length && Date.now() < until) {
				const href = all[next++];
				try {
					const answered = await fetch(href, { credentials: 'omit' });
					if (!answered.ok) continue;
					const page = new DOMParser().parseFromString(await answered.text(), 'text/html');
					const things = [];
					for (const script of page.querySelectorAll('script[type="application/ld+json"]')) {
						try {
							collect(JSON.parse(script.textContent), things);
						} catch {}
					}
					told.push(...things.filter((thing) => typed(thing, 'Question')));
					const product = things.find((thing) => (typed(thing, 'Product') || typed(thing, 'ProductGroup')) && thing.name);
					if (product) found.set(href, enriched(shaped(product, href), page));
				} catch {}
			}
		};
		await Promise.all(Array.from({ length: 6 }, go));
		if (found.size) {
			const by = new Map();
			for (const one of products) by.set(one.url ? (within(one.url)?.origin ?? '') + (within(one.url)?.pathname ?? one.url) : one.name, one);
			for (const [href, product] of found) by.set(href, { ...by.get(href), ...product });
			products.splice(0, products.length, ...by.values());
			from = 'datos';
			more ||= all.length < pages.size;
		}
	}
	// Lo que la portada declara como «producto» de todo el negocio no es uno: se queda fuera, habiendo otros.
	if (products.length > 1) {
		const real = products.filter((one) => one.url !== home && one.url !== location.origin);
		if (real.length) products.splice(0, products.length, ...real);
	}

	// Lo que el negocio dice de sí mismo, útil para vender: dónde está, cuándo atiende, a dónde entrega, cómo se paga, y
	// lo que contesta a lo que más le preguntan. De lo que declara la página, y de su página de preguntas, si la enlaza.
	const info = [];
	const tell = (title, text) => {
		const said = plain(text, 520);
		if (said && info.length < 26 && !info.some((one) => one.text === said)) info.push({ title: cap(title, 70), text: said });
	};
	// Lo que una página declara lo dice en inglés (los días, las formas de pago): dicho como lo diría el negocio.
	const ours = { Monday: 'lunes', Tuesday: 'martes', Wednesday: 'miércoles', Thursday: 'jueves', Friday: 'viernes', Saturday: 'sábado', Sunday: 'domingo', Cash: 'efectivo', 'Credit Card': 'tarjeta de crédito', 'Debit Card': 'tarjeta débito', 'Bank Transfer': 'transferencia' };
	const worded = (text) => String(text).replace(/Monday|Tuesday|Wednesday|Thursday|Friday|Saturday|Sunday|Credit Card|Debit Card|Bank Transfer|Cash/g, (word) => ours[word]);
	const listed = (value) => worded([value].flat().map((one) => (typeof one === 'string' ? one : one?.name ?? '')).filter(Boolean).join(', '));
	const shop = things.find((thing) => thing.name && (thing.address || thing.openingHours || thing.openingHoursSpecification || thing.areaServed));
	if (shop) {
		tell('Quiénes somos', shop.description);
		tell('Lema', shop.slogan);
		const address = shop.address;
		tell('Dirección', typeof address === 'string' ? address : [address?.streetAddress, address?.addressLocality, address?.addressRegion].filter(Boolean).join(', '));
		const hours = [shop.openingHoursSpecification].flat().filter(Boolean);
		tell(
			'Horario',
			hours.length
				? hours.map((one) => worded(`${[one.dayOfWeek].flat().map((day) => String(day).split('/').pop()).join(', ')}: ${one.opens ?? ''}–${one.closes ?? ''}`)).join('; ')
				: listed(shop.openingHours)
		);
		tell('Zonas de entrega', listed(shop.areaServed));
		tell('Formas de pago', listed(shop.paymentAccepted));
		tell('Teléfono', shop.telephone);
	}
	const asks = document.querySelector('a[href*="pregunta" i], a[href*="faq" i]');
	const more_asked = asks && within(asks.getAttribute('href') || '');
	if (more_asked && more_asked.pathname !== location.pathname) {
		try {
			const answered = await fetch(more_asked.href, { credentials: 'omit' });
			const page = answered.ok ? new DOMParser().parseFromString(await answered.text(), 'text/html') : null;
			for (const script of page?.querySelectorAll('script[type="application/ld+json"]') ?? []) {
				try {
					const there = [];
					collect(JSON.parse(script.textContent), there);
					told.push(...there.filter((thing) => typed(thing, 'Question')));
				} catch {}
			}
		} catch {}
	}
	for (const one of [...things.filter((thing) => typed(thing, 'Question')), ...told]) {
		const answer = [one.acceptedAnswer].flat()[0];
		if (one.name && answer?.text) tell(`Pregunta: ${one.name}`, answer.text);
	}

	// Quién es el negocio, por lo que la página dice.
	const who = things.find((thing) => ['Organization', 'LocalBusiness', 'Store', 'OnlineStore', 'WebSite'].some((type) => typed(thing, type)) && thing.name);
	const contacts = { phones: [], whatsapp: [], emails: [], social: [] };
	const add = (list, value) => {
		if (value && !list.includes(value) && list.length < 8) list.push(value);
	};
	const own = location.hostname.replace(/^www\./, '');
	for (const one of document.querySelectorAll('a[href]')) {
		const raw = one.getAttribute('href') || '';
		if (/^tel:/i.test(raw)) add(contacts.phones, raw.slice(4).trim());
		else if (/^mailto:/i.test(raw)) add(contacts.emails, raw.slice(7).split('?')[0].trim());
		else {
			const href = abs(raw);
			if (!href) continue;
			const host = new URL(href).hostname.replace(/^www\./, '');
			if (/^(wa\.me|api\.whatsapp\.com|web\.whatsapp\.com|wa\.link)$/.test(host)) add(contacts.whatsapp, href);
			else if (host !== own && /(^|\.)(instagram|facebook|tiktok|youtube|x|twitter|linkedin|pinterest)\.com$|^t\.me$/.test(host)) add(contacts.social, href);
		}
	}
	const seen = new Set();
	const unique = products.filter((one) => one.name && !seen.has(one.url ?? one.name) && seen.add(one.url ?? one.name));
	return {
		from,
		more: more || unique.length > most,
		currency: cap(currency, 8),
		site: {
			name: cap(meta('og:site_name') || who?.name || document.title, 120),
			description: cap(meta('description') || meta('og:description') || who?.description, 400),
			url: location.origin,
			contacts,
			info
		},
		products: unique.slice(0, most)
	};
})()
