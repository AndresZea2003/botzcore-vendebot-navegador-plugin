// Se comprueba el formulario por etapas, porque elegir una opción o adjuntar fotos puede volver a dibujarlo.
async (d, config, origin, action, args) => {
	const a = config.listing;
	const wait = (ms) => new Promise((done) => setTimeout(done, ms));
	const form = () => d.only(document, a.form);
	const fields = Object.keys(a.fields).filter((name) => Object.hasOwn(args?.listing ?? {}, name));
	const field = (root, name) => {
		const { selectors, names } = a.fields[name];
		return d.only(root, selectors) || described(root, names);
	};
	const namesMatch = (names, text) => names.some((name) => d.key(name) === d.key(text));
	const described = (root, names) => {
		const matches = d.all(root, [a.controls]).filter((one) => [d.label(one), one.getAttribute('placeholder'), ...[...(one.labels ?? [])].map((label) => label.innerText), ...(one.getAttribute('aria-labelledby') ?? '').split(/\s+/).filter(Boolean).map((id) => document.getElementById(id)?.innerText)].some((text) => namesMatch(names, text)));
		return matches.length === 1 ? matches[0] : null;
	};
	const photoCount = (root) => d.all(root, a.photos).length;
	const file = (root) => {
		const found = [...root.querySelectorAll(a.file)];
		return found.length === 1 ? found[0] : null;
	};
	const dropDown = (one) => one.matches('select, [role="combobox"], [aria-haspopup="listbox"]');
	const optionShown = (one, wanted) => {
		if (one.matches('select')) return namesMatch([wanted], d.label(one.selectedOptions[0]));
		return [one.value, one.getAttribute('aria-valuetext'), one.innerText].some((text) => namesMatch([wanted], text));
	};
	const empty = (one, name) => {
		if (!one) return true;
		if (one.matches('select')) return !one.value;
		if (!dropDown(one)) return !d.value(one).trim();
		const text = d.clean(one.value || one.getAttribute('aria-valuetext') || one.innerText);
		return !text || namesMatch(a.fields[name].names, text) || namesMatch(a.placeholders, text);
	};
	const matches = (one, name, wanted) => {
		if (!one) return false;
		if (dropDown(one)) return optionShown(one, wanted);
		if (name === 'price') {
			const actual = d.value(one).trim();
			return /^\d+(?:[.,]\d{1,2})?$/.test(actual) && Number(actual.replace(',', '.')) === Number(wanted);
		}
		return d.value(one) === wanted;
	};
	const choose = async (one, wanted) => {
		if (one.matches('select')) {
			const options = [...one.options].filter((option) => !option.disabled && namesMatch([wanted], d.label(option)));
			if (options.length !== 1) return false;
			Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(one, options[0].value);
			one.dispatchEvent(new Event('input', { bubbles: true }));
			one.dispatchEvent(new Event('change', { bubbles: true }));
			return true;
		}
		if (!d.press(one)) return false;
		for (let attempt = 0; attempt < 12; attempt++) {
			const controlled = document.getElementById(one.getAttribute('aria-controls'));
			const options = d.all(controlled ?? document, controlled ? a.controlledOptions : a.options).filter((option) => !option.matches('[aria-disabled="true"]') && namesMatch([wanted], d.label(option)));
			if (options.length === 1) {
				return d.press(options[0]);
			}
			if (options.length > 1) return false;
			await wait(100);
		}
		return false;
	};
	const here = () => location.origin === origin && a.path.test(location.pathname);
	const slot = Symbol.for('navegador.marketplace.borrador');
	if (action === 'success') {
		return location.origin === origin && d.all(document, a.success).some((one) => a.successWords.test(d.label(one)));
	}
	if (location.origin === origin && (config.loginPath.test(location.pathname) || d.first(document, config.login))) return d.wrong('Inicia sesión en Facebook para abrir el formulario de Marketplace.');
	if (!here()) return { pending: 'No se abrió el formulario para publicar en Marketplace.' };
	const root = form();
	if (!root) return { pending: 'No se encontró el formulario para publicar en Marketplace.' };
	const signature = JSON.stringify(args.listing);
	const draft = window[slot];
	const check = () => {
		const now = form();
		const missing = fields.find((name) => !matches(field(now, name), name, args.listing[name]));
		if (missing) return d.wrong(`Revisa el campo «${a.fields[missing].names[1]}»: el formulario no muestra el valor pedido.`);
		if (photoCount(now) !== args.listing.photos.length) return { pending: 'El formulario no muestra todas las fotos pedidas. Revisa el borrador en Marketplace.' };
		return { filled: args.listing };
	};
	if (action === 'prepare') {
		if (draft?.signature === signature && !draft.advanced) {
			const checked = check();
			if (checked.filled) return { reuse: true };
		}
		const missing = fields.find((name) => !field(root, name));
		if (missing) return { pending: `No se encontró el campo «${a.fields[missing].names[1]}» en Marketplace.` };
		if (args.listing.photos.length && !file(root)) return { pending: 'No se encontró dónde adjuntar las fotos en Marketplace.' };
		if (photoCount(root) || file(root)?.files.length || Object.keys(a.fields).some((name) => !empty(field(root, name), name))) return d.wrong('Ya hay un borrador de publicación. Revísalo antes de continuar.');
		return { reuse: false };
	}
	if (action === 'fill') {
		const ready = Object.keys(a.fields).every((name) => empty(field(root, name), name));
		if (!ready || photoCount(root) || file(root)?.files.length) return d.wrong('El formulario cambió. Revisa el borrador antes de continuar.');
		for (const name of fields) {
			if (!here()) return d.wrong('El formulario de Marketplace dejó de estar abierto.');
			const one = field(form(), name);
			const wanted = args.listing[name];
			const put = one && empty(one, name) && (dropDown(one) ? await choose(one, wanted) : d.setText(one, wanted));
			if (!put) return d.wrong(`No se pudo rellenar «${a.fields[name].names[1]}» en Marketplace. Revisa el borrador.`);
			await wait(100);
		}
		if (args.photos.length) {
			const input = here() && form() && file(form());
			if (!input || !d.attach(input, args.photos)) return d.wrong('No se pudieron adjuntar las fotos. Revisa el borrador en Marketplace.');
		}
		window[slot] = { signature, advanced: false };
		return true;
	}
	if (draft?.signature !== signature) return d.wrong('El borrador cambió. Revísalo antes de publicar.');
	if (action === 'check') return check();
	if (action === 'publish') {
		if (args.dry !== false) return d.wrong('Falta la autorización para publicar en Marketplace.');
		if (!draft.advanced) {
			const checked = check();
			if (!checked.filled) return checked;
		}
		const publish = d.button(root, config.buttons, a.publish);
		if (publish) {
			if (!d.press(publish)) return d.wrong('No se pudo pulsar Publicar. Revisa el formulario de Marketplace.');
			delete window[slot];
			return { clicked: true };
		}
		const next = !draft.advanced && d.button(root, config.buttons, a.next);
		if (next) {
			if (!d.press(next)) return d.wrong('No se pudo avanzar. Revisa el formulario de Marketplace.');
			draft.advanced = true;
		}
		return { pending: 'No se encontró el botón Publicar en Marketplace. Revisa el formulario.' };
	}
	return d.wrong('No se reconoce esa orden de Marketplace.');
}
