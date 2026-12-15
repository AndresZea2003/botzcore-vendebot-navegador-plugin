// Una única forma de leer y manejar chats. El adaptador acota cada búsqueda a lo que se conoce de su página.
(d, a, origin, action, args) => {
	a = {
		emptyList: ['[data-testid="empty-inbox"]', '[aria-label="No conversations" i], [aria-label="No hay conversaciones" i]'],
		messageTime: ['time', '[data-testid="message-timestamp"]', '[data-timestamp]'],
		ownMessage: /^(?:you|tú)(?:\s+(?:sent|enviaste)\b|\s*:)/i,
		...a,
	};
	const fail = (text) => d.wrong(`${text} en ${a.name}.`);
	const pending = (text) => ({ pending: `${text} en ${a.name}.` });
	const here = new URL(location.href);
	const ownOrigin = here.origin === origin || a.origins?.includes(here.origin);
	const phase = () => {
		if (!ownOrigin) return a.loginOrigins?.includes(here.origin) && a.loginPath.test(here.pathname) ? 'login' : 'away';
		if (a.loginPath.test(here.pathname) || d.first(document, a.login)) return 'login';
		if (!a.inboxPath.test(here.pathname)) return 'away';
		if (d.first(document, a.list)) return 'ready';
		// La lista está, pero la página la tapa con un aviso suyo (un diálogo que deja lo demás sin poder tocarse): lo tiene
		// que ver su persona, que lo responde o lo cierra.
		if (document.querySelector('[role="dialog"]') && a.list.some((selector) => document.querySelector(selector))) return 'notice';
		return 'loading';
	};
	const state = phase();
	if (action === 'state') return state;
	if (state === 'login') return fail('Inicia sesión');
	if (state === 'notice') return fail('Hay un aviso abierto que tapa los chats: respóndelo o ciérralo');
	if (state !== 'ready') return fail('No se encontró la lista de chats');

	const thread = (url) => {
		if (url.origin !== here.origin || !a.inboxPath.test(url.pathname)) return '';
		return url.pathname.match(a.threadPath)?.[1] || a.threadQuery?.map((name) => url.searchParams.get(name)).find(Boolean) || '';
	};
	const picture = (root) => d.first(root, a.avatar);
	const time = (node) => node?.getAttribute('datetime') || node?.getAttribute('data-timestamp') || d.label(node);
	// Lo primero que haya, se vea o no: una lista que la página tiene a un lado, oculta, sigue siendo una lista.
	const any = (root, selectors = []) => {
		for (const selector of selectors) {
			const found = root?.querySelector(selector);
			if (found) return found;
		}
		return null;
	};
	const seen = (one) => !!one && one.getClientRects().length > 0 && getComputedStyle(one).visibility === 'visible' && !one.closest('[aria-hidden="true"], [inert]');
	// Las listas de chats: la de siempre y, donde el adaptador las conoce (`lists`), las de sus carpetas, como la de
	// Marketplace en Facebook. Una carpeta, una vez abierta, se queda en la página aunque se vuelva a la lista normal.
	const lists = () =>
		a.lists ? a.lists.map(({ list, folder }) => ({ grid: document.querySelector(list), folder })).filter(({ grid }) => grid) : [{ grid: d.first(document, a.list) }];
	const rows = () => {
		const byId = new Map();
		for (const { grid, folder } of lists()) {
			const found = a.lists ? a.rows.map((selector) => [...grid.querySelectorAll(selector)]).find((all) => all.length) ?? [] : d.all(grid, a.rows);
			for (const row of found) {
				if ((row.target && row.target !== '_self') || row.hasAttribute('download')) continue;
				const id = thread(new URL(row.href));
				if (!id || byId.has(id)) continue;
				const name = d.label(any(row, a.rowName)) || d.clean(row.getAttribute('aria-label'));
				if (!name) continue;
				const badge = any(row, a.unread);
				const unread = a.unreadOf ? a.unreadOf(row) : badge ? Number(d.label(badge).match(/\d+/)?.[0]) || 1 : 0;
				// Lo último que dice la fila, como una huella (`tail`) y no su texto: cambia cuando llega algo, aunque el chat
				// ya esté leído porque alguien lo tiene abierto. Y si eso último lo escribió el propio negocio (`mine`).
				const preview = a.previewOf ? d.clean(a.previewOf(row)) : '';
				const tail = preview ? [...preview].reduce((n, char) => Math.imul(n ^ char.codePointAt(0), 16777619), 2166136261) >>> 0 : 0;
				const mine = !!preview && !!a.ownPreview?.test(preview);
				byId.set(id, { id, row, grid, folder, info: { name, unread, muted: !!any(row, a.muted), photo: !!any(row, a.avatar), time: time(any(row, a.rowTime)), ...(folder && { folder }), ...(preview && { tail: tail.toString(36), mine }) } });
			}
		}
		return [...byId.values()];
	};
	if (action === 'chats' || action === 'open') {
		// Una carpeta que la página aún no abrió no tiene lista: se abre una vez, y se vuelve a preguntar.
		for (const { list, folder } of a.lists ?? []) {
			if (!folder || document.querySelector(list)) continue;
			const button = a.folderButton?.(folder);
			if (button && d.press(button)) return pending(`Abriendo la carpeta ${folder}`);
		}
		const found = rows();
		if (action === 'chats') {
			if (!found.length && !d.first(document, a.emptyList)) return fail('No se encontraron las filas de la lista de chats');
			return found.map(({ info }) => info);
		}
		const matches = found.filter(({ info }) => d.key(info.name) === d.key(args.name));
		if (!matches.length) return fail('Ese chat no está a la vista');
		const { id, row, grid, folder } = matches[0];
		if (matches.some((match) => match.id !== id)) return fail('Hay varios chats con ese nombre');
		if (thread(here) === id) return { id };
		// Su fila está en la otra lista, la que no se ve: primero se pasa a ella.
		if (!seen(grid)) {
			const toggle = folder ? a.folderButton?.(folder) : any(document, a.back ?? []);
			if (!d.press(toggle)) return fail(folder ? `No se pudo abrir la carpeta ${folder}` : 'No se pudo volver a la lista de chats');
			return pending(folder ? `Abriendo la carpeta ${folder}` : 'Volviendo a la lista de chats');
		}
		if (!d.press(row)) return fail('No se pudo pulsar el chat de la lista');
		return { id };
	}

	const current = thread(here);
	if (!current || current !== args.id) return pending('No se pudo abrir o identificar el chat');
	const pane = d.first(document, a.pane);
	const header = d.first(pane, a.header);
	// Donde la página no trae un encabezado propio del chat, su adaptador dice de dónde sale con quién es (`nameOf`).
	const name = a.nameOf ? d.clean(a.nameOf(pane)) : d.label(d.first(header, a.headerName));
	// Hay páginas que no llaman igual a un chat en la lista y en el chat abierto: su adaptador dice cuándo es el mismo.
	const same = a.sameChat ? a.sameChat(args.name, name, d.key) : d.key(name) === d.key(args.name);
	if (!name || !same) return pending('No se pudo comprobar el nombre del chat abierto');
	const box = d.only(pane, a.composer);
	const area = box?.closest(a.composerArea);
	const preview = () => d.first(area, a.preview);
	const photoInput = () => {
		const found = area ? [...area.querySelectorAll(a.file)] : [];
		return found.length === 1 ? found[0] : null;
	};
	const parts = (node, skip) => {
		if (node === skip) return '';
		if (node.nodeType === Node.TEXT_NODE) return node.nodeValue;
		if (node.nodeType !== Node.ELEMENT_NODE) return '';
		if (node.tagName === 'IMG') return node.getAttribute('alt') ?? '';
		if (node.tagName === 'BR') return '\n';
		return [...node.childNodes].map((child) => parts(child, skip)).join('');
	};
	const direction = (row, bubble, log) => {
		const marked = row.getAttribute('data-message-direction')?.toLowerCase();
		if (['out', 'outgoing', 'sent'].includes(marked)) return true;
		if (['in', 'incoming', 'received'].includes(marked)) return false;
		const own = row.getAttribute('data-is-own-message') ?? row.getAttribute('data-is-outgoing');
		if (own === 'true' || own === 'false') return own === 'true';
		if (a.ownMessage.test(d.label(row))) return true;
		// Solo se usa la alineación cuando la burbuja ocupa claramente uno de los lados del historial.
		const outer = log.getBoundingClientRect();
		const inner = bubble.getBoundingClientRect();
		const offset = inner.left + inner.width / 2 - (outer.left + outer.width / 2);
		return Math.abs(offset) > outer.width * 0.1 ? offset > 0 : null;
	};
	const hash = (words) => {
		let n = 2166136261;
		for (const char of words) n = Math.imul(n ^ char.codePointAt(0), 16777619);
		return (n >>> 0).toString(36);
	};
	if (action === 'read') {
		const log = d.first(pane, a.log);
		const empty = d.first(pane, a.emptyLog);
		if (!log && !empty) return pending('No se encontró el historial del chat');
		if (d.first(log, a.loading)) return pending('El historial del chat todavía se está cargando');
		const counts = new Map();
		const messages = d.all(log, a.message).flatMap((row) => {
			const quote = d.first(row, a.quoted);
			const words = d.all(row, a.messageText).find((text) => !quote?.contains(text));
			const audio = d.first(row, a.audio);
			const media = d.first(row, a.media);
			const native = row.getAttribute('data-message-id') || row.getAttribute('data-item-id');
			if (!native && !words && !audio && !media) return [];
			const bubble = d.first(row, a.bubble) || words || audio || media || row;
			// Donde la página dice ella misma quién escribió cada cosa, su adaptador lo lee de ahí (`sideOf`); lo que es un
			// aviso de la página y no un mensaje de nadie, lo deja fuera.
			const out = a.sideOf ? a.sideOf(row) : direction(row, bubble, log);
			if (out === 'skip') return [];
			const text = words ? parts(words, quote).trim() : '';
			const quoted = quote ? parts(quote).trim() : '';
			const at = a.whenOf ? a.whenOf(row) : time(d.first(row, a.messageTime));
			const kind = audio ? 'audio' : media ? 'photo' : text ? 'text' : 'other';
			const base = native ? `id:${native}` : `visible:${hash(JSON.stringify([current, out, text, at, kind, quoted, media?.getAttribute('src')]))}`;
			const count = (counts.get(base) ?? 0) + 1;
			counts.set(base, count);
			return [{ id: count === 1 ? base : `${base}:${count}`, out, text, at, kind, quoted }];
		}).slice(-args.most);
		if (!messages.length && !empty) return pending('No se encontraron los mensajes del chat');
		if (messages.some((one) => one.out === null)) return pending('No se pudo distinguir quién escribió un mensaje');
		const face = picture(header)?.getBoundingClientRect();
	// El nombre que se pidió, ya comprobado arriba: es por el que quien pregunta conoce al chat (en Marketplace, el chat
	// abierto se llama distinto que en la lista).
	return { name: args.name, group: !!d.first(header, a.group), messages, box: box ? { text: d.value(box) } : null, preview: !!preview(), files: photoInput()?.files.length ?? 0, face: face && face.width > 8 ? { x: face.left, y: face.top, width: face.width, height: face.height } : null };
	}
	if (!d.editable(box) || !area || !pane.contains(area)) return fail('No se encontró la caja para escribir en ese chat');
	// Solo se envía o borra lo que esta misma orden dejó en esta caja de este chat.
	const slot = Symbol.for('navegador.canal.borrador');
	if (action === 'type') {
		const input = photoInput();
		if (d.value(box).trim() || preview() || input?.files.length) return fail('Hay un borrador en ese chat. Revísalo');
		if (args.photo) {
			if (!input) return fail('No se encontró dónde adjuntar la foto');
			if (!d.attach(input, [args.photo])) return fail('No se pudo adjuntar la foto');
		}
		// Donde el adaptador lo pide (`paste`), una caja de texto enriquecido recibe el texto pegado y no tecleado.
		const typed = !args.text || (a.paste && box.isContentEditable ? d.paste(box, args.text) : d.setText(box, args.text));
		// Hay cajas (la de Facebook) que tardan un instante en enseñar lo que se les acaba de escribir: vacía todavía, se
		// toma lo escrito por bueno, y el programa comprueba un momento después que de verdad quedó así.
		const text = typed && args.text && !d.value(box) ? args.text : d.value(box);
		window[slot] = { box, current, text, photo: !!args.photo, input, file: input?.files[0] };
		return { typed, text };
	}
	const draft = window[slot];
	// Un borrado que hubo que terminar con una tecla de verdad (abajo): si la caja ya quedó vacía, está hecho.
	if (action === 'clear' && draft?.box === box && draft.current === current && draft.clearing) {
		const left = d.value(box).trim();
		if (!left) {
			delete window[slot];
			return true;
		}
		// Lo que quede tiene que ser parte de lo que esta orden escribió: si no, lo cambió otra mano, y no se toca.
		if (!d.bare(draft.text).includes(d.bare(left))) return fail('El borrador cambió. Revísalo');
		return d.select(box) ? 'keys' : fail('No se pudo seleccionar lo escrito para borrarlo');
	}
	// Se compara por letras y cifras (`bare`): la caja pinta a su manera lo que se le escribió.
	if (draft?.box !== box || draft.current !== current || d.bare(d.value(box)) !== d.bare(draft.text)) return fail('El borrador cambió. Revísalo');
	if (action === 'clear') {
		// Una caja de texto enriquecido (la de Facebook) no se vacía con una orden de la página, y si se le pide lo
		// deshace un instante después: se deja seleccionado lo que esta misma orden escribió, y el programa espera un
		// momento, pulsa Borrar de verdad y vuelve a preguntar. Las demás se vacían aquí.
		const keyed = draft.text && box.isContentEditable;
		if (draft.text && !keyed) d.setText(box, '');
		const photo = preview();
		if (draft.photo && photo) {
			const remove = d.button(photo, a.buttons, a.remove) || d.button(area, a.buttons, a.remove);
			if (!d.press(remove)) return fail('No se pudo quitar la foto del borrador');
		}
		const input = photoInput();
		if (draft.photo && input?.files.length && input === draft.input && input.files[0] === draft.file) {
			input.value = '';
			input.dispatchEvent(new Event('change', { bubbles: true }));
		}
		if (keyed) {
			if (!d.select(box)) return fail('No se pudo seleccionar lo escrito para borrarlo');
			draft.clearing = true;
			return 'keys';
		}
		delete window[slot];
		return true;
	}
	if (action === 'send') {
		if (args.dry !== false) return fail('Falta la autorización para enviar');
		if (d.bare(draft.text) !== d.bare(args.text) || draft.photo !== !!args.photo || draft.photo !== !!preview() || (!draft.photo && photoInput()?.files.length)) return fail('No se pudo comprobar lo que se iba a enviar');
		// Donde la página envía con Enter y no atiende a un clic simulado en su botón (Facebook), el programa pulsa Enter de
		// verdad, con el cursor al final de lo escrito.
		if (a.sendKey === 'enter') {
			box.focus();
			const end = document.createRange();
			end.selectNodeContents(box);
			end.collapse(false);
			const selection = window.getSelection();
			selection.removeAllRanges();
			selection.addRange(end);
			if (document.activeElement !== box) return fail('No se pudo poner el cursor en la caja de ese chat');
			delete window[slot];
			return { key: 'enter' };
		}
		const send = d.button(area, a.buttons, a.send);
		if (!d.press(send)) return fail('No se pudo pulsar Enviar en ese chat');
		delete window[slot];
		return true;
	}
	return fail('No se reconoce esa orden del chat');
}
