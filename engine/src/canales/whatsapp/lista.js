(() => {
	// Los chats que se ven en la lista de WhatsApp Web, de arriba abajo: cómo se llama cada uno, cuántos mensajes tiene
	// sin leer, y lo que hace falta para saber si es de los que se atienden (silenciado, fijado, de cuándo es lo último).
	const rows = [...document.querySelectorAll('#pane-side [role="row"]')];
	return rows
		.map((row) => {
			const name = row.querySelector('[data-testid="cell-frame-title"] span[title]')?.getAttribute('title') ?? '';
			const badge = row.querySelector('[data-testid="icon-unread-count"]');
			const said = badge?.getAttribute('aria-label') ?? '';
			const count = badge ? Number((said.match(/\d+/) ?? [badge.textContent?.trim() || '1'])[0]) || 1 : 0;
			return {
				name,
				unread: count,
				muted: !!row.querySelector('[data-testid^="mute-notifications"]'),
				// Si tiene una foto puesta, y no el dibujo de quien no tiene.
				photo: !!row.querySelector('[data-testid="cell-frame-container"] > div:first-child img'),
				time: row.querySelector('[data-testid="chat-list-timestamp"]')?.textContent?.trim() ?? ''
			};
		})
		.filter((one) => one.name);
})()
