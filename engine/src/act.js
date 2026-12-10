(n, does, chosen) => {
	// Halla una de las cosas que `see.js` numeró y la deja lista para lo que el bot va a hacer con ella: dónde está,
	// para pulsarla con el ratón de verdad; o con el cursor dentro y lo que tenía seleccionado, para escribirle encima.
	const kept = window[Symbol.for('navegador.cosas')];
	const one = kept?.[n - 1]?.deref();
	if (!one || !one.isConnected) return { wrong: 'Ese número ya no está en la página. Mira la página otra vez.' };
	one.scrollIntoView({ block: 'center', inline: 'center' });
	if (does === 'focus') {
		one.focus();
		if (typeof one.select === 'function') one.select();
		else if (one.isContentEditable) {
			const range = document.createRange();
			range.selectNodeContents(one);
			const selection = getSelection();
			selection.removeAllRanges();
			selection.addRange(range);
		}
		return { ok: document.activeElement === one || one.contains(document.activeElement) };
	}
	if (does === 'choose') {
		if (one.tagName !== 'SELECT') return { wrong: 'Eso no es una lista.' };
		const wanted = String(chosen).trim().toLowerCase();
		const option = [...one.options].find((each) => each.innerText.trim().toLowerCase() === wanted) ?? [...one.options].find((each) => each.innerText.toLowerCase().includes(wanted));
		if (!option) return { wrong: 'Esa opción no está en la lista.' };
		one.value = option.value;
		one.dispatchEvent(new Event('input', { bubbles: true }));
		one.dispatchEvent(new Event('change', { bubbles: true }));
		return { ok: true };
	}
	const box = one.getBoundingClientRect();
	return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
}
