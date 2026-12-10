(() => {
	// Cómo está WhatsApp Web en esta pestaña: sin vincular (enseña su código), con la cuenta dentro (su lista de chats),
	// o cargando. Por lo que su página lleva años teniendo: la lista de chats, y el código que se escanea.
	if (location.hostname !== 'web.whatsapp.com') return 'away';
	if (document.querySelector('#pane-side, #side')) return 'ready';
	if (document.querySelector('canvas[aria-label], div[data-ref] canvas, [data-ref]')) return 'qr';
	return 'loading';
})()
