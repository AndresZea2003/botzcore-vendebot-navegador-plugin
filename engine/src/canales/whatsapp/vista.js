(() => {
	// Cómo está la vista que WhatsApp Web enseña de una foto antes de mandarla: si está abierta, dónde se le escribe el
	// pie, y, si pregunta si se descarta, dónde está el botón que dice que sí.
	const at = (one) => {
		const box = one.getBoundingClientRect();
		return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
	};
	const caption = document.querySelector('[data-testid="media-caption-input-container"]');
	const asked = [...document.querySelectorAll('[role="dialog"] button, [data-animate-modal-popup] button')].filter((one) => one.innerText.trim());
	const discard = asked.find((one) => /descartar|discard|verwerfen|ignorer|scarta/i.test(one.innerText)) ?? asked[0];
	return {
		open: !!caption || !!document.querySelector('[data-testid="media-editor-canvas"]'),
		caption: caption ? at(caption) : null,
		discard: discard ? at(discard) : null
	};
})()
