(most) => {
	// El chat abierto: cómo se llama, si es un grupo, y sus últimos mensajes de texto, cada uno con quién lo dijo. Lo que
	// no es texto (audios, fotos, lo borrado) va sin él: se sabe que está, y nada más.
	const main = document.querySelector('#main');
	if (!main) return null;
	const name = main.querySelector('[data-testid="conversation-info-header-chat-title"]')?.textContent?.trim() ?? '';
	const about = main.querySelector('[data-testid="conversation-info-header-button"]')?.getAttribute('aria-label') ?? '';
	const middle = (() => {
		const box = (main.querySelector('[data-testid="conversation-panel-messages"]') ?? main).getBoundingClientRect();
		return box.left + box.width / 2;
	})();
	// Lo que dice un mensaje, con sus emojis: WhatsApp los pinta como imágenes, que llevan el suyo escrito.
	const worded = (node) => {
		if (node.nodeType === 3) return node.nodeValue;
		if (node.nodeType !== 1) return '';
		if (node.tagName === 'IMG') return node.getAttribute('alt') ?? '';
		if (node.tagName === 'BR') return '\n';
		return [...node.childNodes].map(worded).join('');
	};
	const messages = [...main.querySelectorAll('[data-testid^="conv-msg-"]')].slice(-most).map((one) => {
		const bubble = one.querySelector('[data-testid="msg-container"]');
		const box = bubble?.getBoundingClientRect();
		// Lo que cita, si responde a otro mensaje: va en su propia caja, y no es lo que este dice.
		const cites = one.querySelector('[data-testid="quoted-message"], [aria-label="Mensaje citado"], [aria-label="Quoted message"]');
		const said = [...one.querySelectorAll('[data-testid="selectable-text"]')].find((text) => !cites || !cites.contains(text)) ?? null;
		return {
			quoted: cites ? worded(cites).trim() : '',
			id: one.getAttribute('data-testid').slice('conv-msg-'.length),
			// Lo propio va a la derecha, lo del otro a la izquierda: vale en cualquier idioma.
			out: box ? box.left + box.width / 2 > middle : false,
			text: said ? worded(said).trim() : '',
			// Lo que no es texto, por lo que se ve de ello: una nota de voz o un audio (se reproduce), o una foto o un video.
			kind: one.querySelector('[data-icon*="audio"], [data-icon*="ptt"], [data-testid*="audio"], [data-testid*="ptt"], button[aria-label*="voz" i], button[aria-label*="voice" i]')
				? 'audio'
				: one.querySelector('[data-testid*="image"], [data-testid*="video"], [data-icon*="video"], img[src^="blob:"]')
					? 'photo'
					: said
						? 'text'
						: 'other',
			at: (one.querySelector('[data-pre-plain-text]')?.getAttribute('data-pre-plain-text') ?? '').replace(/^\[([^\]]*)\].*$/s, '$1')
		};
	});
	// Su foto, si tiene una puesta: dónde está en la cabecera, para sacarla de lo que se ve.
	const face = main.querySelector('[data-testid="conversation-header-avatar"] img')?.getBoundingClientRect();
	const box = main.querySelector('[data-testid="conversation-compose-box-input"]');
	const at = box?.getBoundingClientRect();
	return {
		name,
		group: /grupo|group|gruppe|groupe/i.test(about),
		messages,
		face: face && face.width > 8 ? { x: face.left, y: face.top, width: face.width, height: face.height } : null,
		// Dónde se escribe, y lo que tiene escrito.
		box: at ? { x: at.left + Math.min(at.width / 2, 120), y: at.top + at.height / 2, text: box.innerText.replace(/\n$/, '') } : null
	};
}
