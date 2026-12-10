(async () => {
	// Corre en una pestaña abierta en la dirección de una foto: la trae (de ahí mismo, que es su sitio), mira que sea
	// una imagen, y la da como JPEG de un tamaño razonable, que es como cualquier canal la recibe como foto. Una
	// transparente queda sobre blanco.
	try {
		const got = await fetch(location.href);
		if (!got.ok) return { wrong: 'Esa foto no se pudo traer.' };
		const blob = await got.blob();
		if (!blob.type.startsWith('image/')) return { wrong: 'Esa dirección no es de una foto.' };
		if (blob.size > 15_000_000) return { wrong: 'Esa foto pesa demasiado.' };
		const drawn = await createImageBitmap(blob);
		const scale = Math.min(1, 1600 / Math.max(drawn.width, drawn.height));
		const canvas = new OffscreenCanvas(Math.max(1, Math.round(drawn.width * scale)), Math.max(1, Math.round(drawn.height * scale)));
		const pen = canvas.getContext('2d');
		pen.fillStyle = '#fff';
		pen.fillRect(0, 0, canvas.width, canvas.height);
		pen.drawImage(drawn, 0, 0, canvas.width, canvas.height);
		const out = await canvas.convertToBlob({ type: 'image/jpeg', quality: 0.88 });
		const data = await new Promise((done) => {
			const reader = new FileReader();
			reader.onload = () => done(String(reader.result));
			reader.readAsDataURL(out);
		});
		return { data: data.slice(data.indexOf(',') + 1), wide: canvas.width, tall: canvas.height };
	} catch {
		return { wrong: 'Esa foto no se pudo traer.' };
	}
})()
