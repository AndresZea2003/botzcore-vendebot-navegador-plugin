(muted) => {
	// Calla, o deja de callar, lo que suena en una página, sin cerrarla: sus audios y videos. Corre en un mundo aparte
	// del de la página (que no ve nada de esto), en cada marco, al cargarse y cada vez que se cambia. Lo que cada cosa
	// tenía antes se recuerda, para dejarla como estaba: un video que la página tenía callado sigue callado.
	const state = (globalThis.__navegador_mudo ??= { muted: false, was: new WeakMap(), watching: false });
	const all = () => document.querySelectorAll('audio, video');
	const hush = (one) => {
		if (!state.was.has(one)) state.was.set(one, one.muted);
		if (!one.muted) one.muted = true;
	};
	if (muted) {
		state.muted = true;
		for (const one of all()) hush(one);
		if (!state.watching) {
			state.watching = true;
			// Lo que llegue después, y lo que la página vuelva a hacer sonar por su cuenta.
			new MutationObserver(() => {
				if (state.muted) for (const one of all()) hush(one);
			}).observe(document, { childList: true, subtree: true });
			for (const heard of ['play', 'volumechange'])
				document.addEventListener(
					heard,
					(event) => {
						if (state.muted && event.target instanceof HTMLMediaElement) hush(event.target);
					},
					true
				);
		}
	} else if (state.muted) {
		state.muted = false;
		for (const one of all()) {
			if (!state.was.has(one)) continue;
			one.muted = state.was.get(one);
			state.was.delete(one);
		}
	}
}
