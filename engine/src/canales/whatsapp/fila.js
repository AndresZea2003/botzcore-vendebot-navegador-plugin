(name) => {
	// Dónde está en la lista el chat que se llama así, para pulsarlo con el ratón de verdad (a lo que no es un clic de
	// verdad, WhatsApp Web no le hace caso). Nada, si no está a la vista.
	const rows = [...document.querySelectorAll('#pane-side [role="row"]')];
	const row = rows.find((one) => one.querySelector('[data-testid="cell-frame-title"] span[title]')?.getAttribute('title') === name);
	if (!row) return null;
	row.scrollIntoView({ block: 'center' });
	const box = row.getBoundingClientRect();
	// Su foto, si tiene una puesta: dónde está en su fila, para sacarla de lo que se ve.
	// La foto va en lo primero de la fila; quien no tiene una lleva ahí un dibujo, que no es una imagen.
	const face = row.querySelector('[data-testid="cell-frame-container"] > div:first-child img')?.getBoundingClientRect();
	return { x: box.left + box.width / 2, y: box.top + box.height / 2, face: face && face.width > 24 && Math.abs(face.width - face.height) < 4 ? { x: face.left, y: face.top, width: face.width, height: face.height } : null };
}
