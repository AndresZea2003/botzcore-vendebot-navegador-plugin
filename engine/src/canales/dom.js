// Las búsquedas y los controles son comunes. Cada adaptador dice dónde buscarlos en su página.
(() => {
	const clean = (text) => (text ?? '').replace(/\s+/g, ' ').trim();
	const key = (text) => clean(text).normalize('NFC').toLowerCase();
	const shown = (one) => one.getClientRects().length > 0 && getComputedStyle(one).visibility === 'visible' && !one.closest('[aria-hidden="true"], [inert]');
	const all = (root, selectors = []) => {
		if (!root) return [];
		for (const selector of selectors) {
			const found = [...root.querySelectorAll(selector)].filter(shown);
			if (found.length) return found;
		}
		return [];
	};
	const first = (root, selectors) => all(root, selectors)[0];
	const only = (root, selectors) => {
		const found = all(root, selectors);
		return found.length === 1 ? found[0] : null;
	};
	const label = (one) => clean(one?.getAttribute('aria-label') || one?.getAttribute('title') || one?.innerText || one?.textContent);
	const editable = (one) => one && !one.matches(':disabled, [aria-disabled="true"], [readonly], [aria-readonly="true"]') && (one.isContentEditable || one.matches('textarea, input:not([type="password"]):not([type="file"])'));
	const value = (one) => (one?.value ?? one?.innerText?.replace(/\n$/, '') ?? '').replace(/\r\n?/g, '\n');
	const select = (one) => {
		one.focus();
		if (document.activeElement !== one) return false;
		if (one.isContentEditable) {
			const range = document.createRange();
			range.selectNodeContents(one);
			const selection = window.getSelection();
			selection.removeAllRanges();
			selection.addRange(range);
		} else {
			one.select();
		}
		return true;
	};
	const setText = (one, text) => {
		if (!editable(one)) return false;
		// El evento input deja que el formulario recoja el valor, también cuando usa un campo numérico.
		if (one.matches('input, textarea')) {
			const proto = one.matches('input') ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
			Object.getOwnPropertyDescriptor(proto, 'value').set.call(one, text);
			one.dispatchEvent(new Event('input', { bubbles: true }));
			one.dispatchEvent(new Event('change', { bubbles: true }));
			return true;
		}
		return select(one) && document.execCommand(text ? 'insertText' : 'delete', false, text);
	};
	const wrong = (message) => ({ wrong: message });
	const button = (root, selectors, labels) => {
		const matches = all(root, selectors).filter((one) => labels.some((name) => key(name) === key(label(one))));
		return matches.length === 1 && !matches[0].matches(':disabled, [aria-disabled="true"]') ? matches[0] : null;
	};
	const press = (one) => {
		if (!one) return false;
		one.scrollIntoView({ block: 'nearest', inline: 'nearest', behavior: 'instant' });
		const box = one.getBoundingClientRect();
		const hit = document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2);
		// Si hay un aviso encima, primero tiene que verlo la persona.
		if (!one.contains(hit)) return false;
		one.click();
		return true;
	};
	const attach = (field, photos) => {
		if (field.files.length) return false;
		const carried = new DataTransfer();
		for (const [index, photo] of photos.entries()) {
			const bytes = Uint8Array.from(atob(photo), (one) => one.charCodeAt(0));
			carried.items.add(new File([bytes], `foto-${index + 1}.jpg`, { type: 'image/jpeg' }));
		}
		field.files = carried.files;
		field.dispatchEvent(new Event('input', { bubbles: true }));
		field.dispatchEvent(new Event('change', { bubbles: true }));
		return true;
	};
	// Pone un texto entero en una caja de texto enriquecido como quien lo pega (como escribir.js de WhatsApp): tecleado
	// o insertado, la caja lo arregla a su manera (listas, negritas, párrafos), y lo que queda no es lo que se quería.
	const paste = (one, text) => {
		if (!editable(one) || !select(one)) return false;
		const carried = new DataTransfer();
		carried.setData('text/plain', text);
		one.dispatchEvent(new ClipboardEvent('paste', { clipboardData: carried, bubbles: true, cancelable: true }));
		return true;
	};
	// Solo sus letras y cifras: lo que una caja de chat no cambia al pintarlo (quita los asteriscos de las negritas, vuelve
	// párrafos los saltos de línea, dibuja los emojis). Es como se compara lo escrito con lo que se quería escribir.
	const bare = (text) => [...(text ?? '')].filter((one) => /[\p{L}\p{N}]/u.test(one)).join('').toLowerCase();
	return { clean, key, all, first, only, label, editable, value, select, setText, paste, bare, wrong, button, press, attach };
})()
