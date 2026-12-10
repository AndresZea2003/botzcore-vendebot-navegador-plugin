(() => {
	// Lo que un bot ve de la página: su texto, y lo que en ella se puede pulsar o rellenar, numerado. Los números se
	// guardan en la página (bajo un símbolo, sin tocar lo que ella pinta) para que `act.js` halle luego cada cosa.
	const cap = (text, most) => {
		text = String(text ?? '')
			.replace(/[ \t ]+/g, ' ')
			.replace(/\s*\n\s*/g, '\n')
			.trim();
		return text.length > most ? `${text.slice(0, most)}…` : text;
	};
	const seen = (one) => {
		const box = one.getBoundingClientRect();
		if (box.width < 4 || box.height < 4) return false;
		const style = getComputedStyle(one);
		return style.visibility !== 'hidden' && style.display !== 'none' && style.opacity !== '0';
	};
	const named = (one) =>
		cap(
			one.getAttribute('aria-label') ||
				one.innerText ||
				one.value ||
				one.getAttribute('placeholder') ||
				one.getAttribute('title') ||
				one.getAttribute('name') ||
				one.querySelector?.('img[alt]')?.getAttribute('alt') ||
				'',
			90
		);
	const labelled = (one) => cap((one.labels && one.labels[0]?.innerText) || one.getAttribute('aria-label') || one.getAttribute('placeholder') || one.getAttribute('name') || one.id || '', 90);
	const kept = [];
	const items = [];
	const put = (one, said) => {
		kept.push(new WeakRef(one));
		items.push({ n: kept.length, ...said });
	};
	const all = document.querySelectorAll('a[href], button, input, select, textarea, [role="button"], [role="link"], [role="tab"], [role="menuitem"], [role="checkbox"], [role="combobox"], [role="searchbox"], [role="textbox"], [contenteditable=""], [contenteditable="true"], summary');
	// Primero lo que está a la vista en la ventana, y luego lo demás, hasta donde cabe.
	const near = [];
	const far = [];
	for (const one of all) {
		if (!seen(one) || one.disabled) continue;
		const box = one.getBoundingClientRect();
		(box.bottom > 0 && box.top < innerHeight ? near : far).push(one);
	}
	for (const one of [...near, ...far]) {
		if (items.length >= 90) break;
		const tag = one.tagName.toLowerCase();
		const role = one.getAttribute('role');
		if (tag === 'input') {
			const type = (one.getAttribute('type') || 'text').toLowerCase();
			if (type === 'hidden') continue;
			if (type === 'password') {
				put(one, { kind: 'campo', label: labelled(one), type: 'contraseña' });
				continue;
			}
			if (/^(submit|button|reset|image)$/.test(type)) put(one, { kind: 'botón', label: named(one) });
			else if (/^(checkbox|radio)$/.test(type)) put(one, { kind: 'casilla', label: labelled(one), value: one.checked ? 'marcada' : 'sin marcar' });
			else put(one, { kind: 'campo', label: labelled(one), type, value: cap(one.value, 80) });
		} else if (tag === 'textarea' || role === 'textbox' || role === 'searchbox' || one.isContentEditable) {
			put(one, { kind: 'campo', label: labelled(one), value: cap(one.value ?? one.innerText, 80) });
		} else if (tag === 'select') {
			put(one, { kind: 'lista', label: labelled(one), value: cap(one.selectedOptions[0]?.innerText, 80), options: [...one.options].slice(0, 30).map((option) => cap(option.innerText, 60)) });
		} else if (tag === 'a' || role === 'link') {
			const label = named(one);
			if (!label) continue;
			let href;
			try {
				href = new URL(one.getAttribute('href') || '', location.href).href;
			} catch {}
			put(one, { kind: 'enlace', label, href: href && /^https?:/.test(href) ? (href.length > 140 ? `${href.slice(0, 140)}…` : href) : undefined });
		} else {
			const label = named(one);
			if (label) put(one, { kind: 'botón', label });
		}
	}
	window[Symbol.for('navegador.cosas')] = kept;
	return {
		url: location.href,
		title: cap(document.title, 200),
		text: cap(document.body?.innerText, 7000),
		items,
		more: near.length + far.length > items.length,
		scrolled: Math.round(scrollY),
		tall: Math.round(document.documentElement.scrollHeight)
	};
})()
