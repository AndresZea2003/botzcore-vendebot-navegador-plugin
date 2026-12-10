(data) => {
	// Pone una foto (JPEG, en base64) en la caja de escribir del chat abierto, como quien la pega: WhatsApp Web la toma
	// y enseña cómo va a quedar antes de mandarla. No pasa por ningún archivo de la máquina.
	const box = document.querySelector('#main [data-testid="conversation-compose-box-input"]');
	if (!box) return { wrong: 'En ese chat no se puede escribir.' };
	const raw = atob(data);
	const bytes = new Uint8Array(raw.length);
	for (let at = 0; at < raw.length; at++) bytes[at] = raw.charCodeAt(at);
	const carried = new DataTransfer();
	carried.items.add(new File([bytes], 'foto.jpg', { type: 'image/jpeg' }));
	box.focus();
	box.dispatchEvent(new ClipboardEvent('paste', { clipboardData: carried, bubbles: true, cancelable: true }));
	return { ok: true };
}
