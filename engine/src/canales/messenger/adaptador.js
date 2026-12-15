// Messenger, donde está la sesión de la persona: dentro de Facebook (facebook.com/messages). En messenger.com pide
// iniciar sesión aparte, y así el mismo inicio de sesión sirve también para Marketplace.
// Calibrado el 12 de diciembre de 2026 contra la página en español: la lista, las filas, lo no leído, el nombre del
// chat abierto, sus mensajes y la caja. Sin calibrar todavía: el botón de enviar con texto escrito, adjuntar una foto,
// los grupos, los silenciados y la página en inglés.
({
	name: 'Messenger',
	origins: ['https://www.facebook.com'],
	loginPath: /^\/(?:login(?:\.php)?|checkpoint)(?:\/|$)/,
	inboxPath: /^\/messages(?:\/(?:e2ee\/)?t\/[^/]+)?\/?$/,
	loginOrigins: ['https://www.facebook.com', 'https://www.messenger.com'],
	threadPath: /^\/messages\/(?:e2ee\/)?t\/([^/]+)\/?$/,
	login: ['form input[type="password"]', 'input[autocomplete="current-password"]'],
	loading: ['[role="progressbar"]', '[aria-busy="true"]'],
	list: ['[role="grid"][aria-label="Chats"]', '[aria-label="Lista de chats"], [aria-label="Chat list"]', '[role="navigation"][aria-label="Chats"]', '[role="grid"]'],
	// Las dos listas: la de chats y la de la carpeta Marketplace, donde van las conversaciones con compradores. La
	// carpeta se abre con su botón, que está en la lista de chats, y se vuelve con «Volver».
	lists: [{ list: '[role="grid"][aria-label="Chats"]' }, { list: '[role="grid"][aria-label="Marketplace"]', folder: 'Marketplace' }],
	folderButton: (folder) => [...document.querySelectorAll('[role="grid"][aria-label="Chats"] [role="row"] [role="button"]')].find((one) => one.innerText.trim().split('\n')[0] === folder) ?? null,
	back: ['[role="navigation"] [aria-label="Volver"]', '[role="navigation"] [aria-label="Back"]'],
	// En Marketplace la lista llama a un chat «Comprador · Artículo», y el chat abierto antepone más palabras al
	// comprador: es el mismo si termina en ese artículo y nombra a ese comprador.
	sameChat(listed, shown, key) {
		if (key(listed) === key(shown)) return true;
		const [who, ...rest] = listed.split(' · ');
		const what = rest.join(' · ');
		return !!what && key(shown).endsWith(key(what)) && key(shown).includes(key(who));
	},
	rows: ['a[role="link"][href*="/messages/"]', 'a[href*="/messages/"]'],
	rowName: ['span[dir="auto"]'],
	// Lo no leído no trae marca propia: su nombre va en negrita (600), y lo leído no (500).
	unreadOf: (row) => (Number(getComputedStyle(row.querySelector('span[dir="auto"]') ?? row).fontWeight) >= 600 ? 1 : 0),
	unread: ['[data-testid="unread-count"]', '[aria-label*="unread" i], [aria-label*="sin leer" i], [aria-label*="no leído" i]'],
	muted: ['[aria-label="Muted" i], [aria-label="Silenciado" i], [data-testid="muted"]'],
	rowTime: ['abbr[aria-label]', 'time'],
	// Lo último del chat, como lo enseña su fila: el segundo texto («Andres: hola», «Tú: claro», «Xuma envió un mensaje de
	// voz»). Lo que escribió el negocio empieza por «Tú:» (en inglés, «You:»).
	previewOf: (row) => row.querySelectorAll('span[dir="auto"]')[1]?.textContent ?? '',
	ownPreview: /^(?:tú|you)\s*:/i,
	avatar: ['[data-testid="avatar"] img', 'img[alt]', 'img'],
	pane: ['[role="main"][aria-label="Conversación"], [role="main"][aria-label="Conversation"]', '[role="main"]', 'main'],
	header: ['[data-testid="conversation-header"]', '[role="banner"]', 'header'],
	// El chat abierto dice con quién es en la etiqueta de su historial.
	nameOf: (pane) => (pane.querySelector('[role="log"]')?.getAttribute('aria-label') ?? '').match(/^(?:Mensajes de la conversación con|Messages in conversation with)\s+(.+)$/i)?.[1] ?? '',
	headerName: ['[data-testid="thread-name"]', '[role="heading"], h1, h2, h3', 'span[dir="auto"]'],
	group: ['[data-testid="group-chat"]', '[aria-label="Group chat" i], [aria-label="Chat de grupo" i]'],
	log: ['[role="log"]', '[aria-label="Mensajes de la conversación"], [aria-label="Messages in conversation"]', '[data-testid="messages-list"]'],
	message: ['[data-message-id]', '[data-testid="message-row"]', '[role="row"]', '[role="listitem"]'],
	// Cada mensaje dice en su etiqueta cuándo, quién y qué: «A las 27 de mayo de 2026, 11:58 pm, Nombre: texto».
	said(row) {
		const found = (row.getAttribute('aria-label') ?? '').match(/^(.*?\d{1,2}:\d{2}(?:\s*[ap]\.?\s*m\.?)?),\s*([^:]{1,80}):\s/i);
		return found ? { when: found[1].replace(/^(?:A las|At)\s+/i, ''), who: found[2].trim() } : undefined;
	},
	// Quién lo escribió: lo dice esa etiqueta, y no dónde cae en la pantalla (el texto ocupa casi todo el ancho). Lo que
	// va centrado es un aviso de Facebook («se inició un chat nuevo»), y no un mensaje de nadie. Sin calibrar: cómo se
	// llama a sí misma la persona en los suyos (se dan por buenos «Tú» y «Enviaste», y sus formas en inglés).
	sideOf(row) {
		const text = [...row.querySelectorAll('[dir="auto"]')].find((one) => !one.closest('h1, h2, h3, h4, h5, h6, [role="heading"]'));
		if (text && getComputedStyle(text).textAlign === 'center') return 'skip';
		const who = this.said(row)?.who ?? (row.querySelector('h1, h2, h3, h4, h5, h6, [role="heading"]')?.textContent ?? '').trim();
		if (who) return /^(?:tú|enviaste|tú enviaste|you|you sent)$/i.test(who);
		// Lo que no es texto (una foto) puede no traer «Nombre:» en su etiqueta: «…, Enviaste una foto».
		const label = row.getAttribute('aria-label') ?? '';
		return /\b(?:enviaste|you sent)\b/i.test(label) ? true : null;
	},
	whenOf(row) {
		return this.said(row)?.when ?? '';
	},
	// El nombre de quien escribe va en un encabezado de la misma fila, que no es lo que dijo.
	messageText: ['[data-testid="message-text"]', '[dir="auto"]:not(h1, h2, h3, h4, h5, h6, [role="heading"]):not(:is(h1, h2, h3, h4, h5, h6, [role="heading"]) *)'],
	bubble: ['[data-testid="message-bubble"]', '[dir="auto"]:not(h1, h2, h3, h4, h5, h6, [role="heading"]):not(:is(h1, h2, h3, h4, h5, h6, [role="heading"]) *)', '[role="presentation"]'],
	quoted: ['[data-testid="quoted-message"]', '[aria-label="Quoted message" i], [aria-label="Mensaje citado" i]'],
	audio: ['audio', '[aria-label*="voice message" i], [aria-label*="mensaje de voz" i]'],
	media: ['[data-testid="message-image"]', 'img[src^="blob:"], img[alt*="photo" i], img[alt*="foto" i], video'],
	emptyLog: ['[data-testid="empty-thread"]', '[aria-label="No messages" i], [aria-label="No hay mensajes" i]'],
	composer: ['[contenteditable="true"][role="textbox"][aria-label="Message" i], [contenteditable="true"][role="textbox"][aria-label="Mensaje" i]', '[contenteditable="true"][role="textbox"]'],
	composerArea: '[role="region"][aria-label="Editor de conversación"], [role="region"][aria-label="Thread composer"], [data-testid="composer"], form',
	buttons: ['button, [role="button"]'],
	send: ['Send', 'Enviar', 'Send message', 'Enviar mensaje', 'Presiona Enter para enviar', 'Press Enter to send'],
	// Su caja es de texto enriquecido: lo escrito se pega entero, y se envía con Enter (su botón no atiende un clic simulado).
	paste: true,
	sendKey: 'enter',
	file: 'input[type="file"]',
	// La foto adjunta aparece en la lista «Archivos adjuntos» de la caja, y se quita con su botón, que nombra el archivo
	// (calibrado el 12 de diciembre de 2026: «Remove attachment: prueba.jpg», en inglés aunque la página esté en español).
	preview: ['[role="list"][aria-label="Archivos adjuntos"] [role="listitem"], [role="list"][aria-label="Attachments"] [role="listitem"]', '[data-testid="attachment-preview"]'],
	remove: ['Remove attachment: foto-1.jpg', 'Quitar archivo adjunto: foto-1.jpg', 'Eliminar archivo adjunto: foto-1.jpg', 'Remove attachment', 'Quitar archivo adjunto'],
})
