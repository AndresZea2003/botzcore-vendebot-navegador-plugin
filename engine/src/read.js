(() => {
	// Lo que una página dice de sí misma y de quien la hizo, para quien la analiza: corrido dentro de ella, sin cambiarla.
	const cap = (text, most) => {
		text = String(text ?? '')
			.replace(/[ \t ]+/g, ' ')
			.replace(/\s*\n\s*/g, '\n')
			.trim();
		return text.length > most ? `${text.slice(0, most)}…` : text;
	};
	const abs = (href) => {
		try {
			const url = new URL(href, location.href);
			return /^https?:$/.test(url.protocol) ? url.href : undefined;
		} catch {
			return undefined;
		}
	};
	const meta = {};
	for (const one of document.querySelectorAll('meta[property], meta[name]')) {
		const name = (one.getAttribute('property') || one.getAttribute('name') || '').toLowerCase();
		const content = one.getAttribute('content');
		if (content && /^(og:|product:|twitter:|business:|place:|description$|keywords$|author$)/.test(name) && !(name in meta)) meta[name] = cap(content, 500);
	}
	// Lo que la página declara con datos estructurados (schema.org): productos, precios, quién es el negocio.
	const data = [];
	let room = 30000;
	for (const one of document.querySelectorAll('script[type="application/ld+json"]')) {
		const text = one.textContent?.trim();
		if (!text || text.length > room) continue;
		try {
			data.push(JSON.parse(text));
			room -= text.length;
		} catch {}
	}
	const own = location.hostname.replace(/^www\./, '');
	const contacts = { phones: [], whatsapp: [], emails: [], social: [] };
	const add = (list, value) => {
		if (value && !list.includes(value) && list.length < 12) list.push(value);
	};
	const links = [];
	const seen = new Set();
	for (const one of document.querySelectorAll('a[href]')) {
		const raw = one.getAttribute('href') || '';
		if (/^tel:/i.test(raw)) {
			add(contacts.phones, raw.slice(4).trim());
			continue;
		}
		if (/^mailto:/i.test(raw)) {
			add(contacts.emails, raw.slice(7).split('?')[0].trim());
			continue;
		}
		const href = abs(raw);
		if (!href) continue;
		const host = new URL(href).hostname.replace(/^www\./, '');
		if (/^(wa\.me|api\.whatsapp\.com|web\.whatsapp\.com|wa\.link)$/.test(host)) {
			add(contacts.whatsapp, href);
			continue;
		}
		if (host !== own && /(^|\.)(instagram|facebook|tiktok|youtube|x|twitter|linkedin|pinterest)\.com$|^t\.me$/.test(host)) {
			add(contacts.social, href);
			continue;
		}
		const key = href.split('#')[0];
		if (seen.has(key) || links.length >= 150) continue;
		seen.add(key);
		const text = cap(one.innerText || one.getAttribute('aria-label') || one.title, 80);
		if (text) links.push({ text, href: key });
	}
	const images = [];
	for (const one of document.images) {
		if (images.length >= 60) break;
		if (one.naturalWidth < 160 || one.naturalHeight < 160) continue;
		const src = abs(one.currentSrc || one.src);
		if (src && !images.some((had) => had.src === src)) images.push({ src, alt: cap(one.alt, 120), wide: one.naturalWidth, tall: one.naturalHeight });
	}
	return {
		url: location.href,
		title: cap(document.title, 300),
		lang: document.documentElement.lang || null,
		canonical: abs(document.querySelector('link[rel="canonical"]')?.getAttribute('href') || '') ?? null,
		icon: abs(document.querySelector('link[rel~="icon"], link[rel="apple-touch-icon"]')?.getAttribute('href') || '/favicon.ico') ?? null,
		meta,
		data,
		headings: [...document.querySelectorAll('h1, h2, h3')]
			.map((one) => cap(one.innerText, 160))
			.filter(Boolean)
			.slice(0, 60),
		text: cap(document.body?.innerText, 40000),
		links,
		images,
		contacts
	};
})()
