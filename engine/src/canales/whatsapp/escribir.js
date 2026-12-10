(field, text) => {
	// Pone un texto, entero y de una vez, en una caja de escribir de WhatsApp Web (la del chat, o la del pie de una foto),
	// como quien lo pega. Tecleado letra a letra, la caja lo va arreglando a su manera mientras se escribe (un guion al
	// empezar la línea lo vuelve una lista, y a la línea siguiente le pone otro), y lo que queda no es lo que se quería.
	const box = document.querySelector(field);
	if (!box) return { wrong: 'En ese chat no se puede escribir.' };
	const carried = new DataTransfer();
	carried.setData('text/plain', text);
	box.focus();
	box.dispatchEvent(new ClipboardEvent('paste', { clipboardData: carried, bubbles: true, cancelable: true }));
	return { ok: true };
}
