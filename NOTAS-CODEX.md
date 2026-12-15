# Navegador en vivo

## Cambios y archivos

- `src/browsing.svelte.ts` descuenta la duración del viaje de la pausa entre imágenes. Por botzcore, después de dos respuestas seguidas sin imagen nueva, espera 250 ms en la página antes de volver a consultar. Así salen menos pedidos en reposo. Una acción del ratón, del teclado o de la barra puede cortar esa pausa. La página pide `look` y `open` juntos, con `look` primero para conocer el resultado de la búsqueda de Chrome o Edge aunque abrirlo tarde.
- `engine/src/browser.rs` despierta el pedido de `frame` cuando llega el primer fotograma y conserva la captura de respaldo si pasan 400 ms sin imagen. Con una imagen disponible, el campo opcional `waitMs` permite esperar por la siguiente o por un cambio en las pestañas, con un máximo de 400 ms. La página pide 250 ms por el puente directo de desarrollo. La conexión de botzcore atiende `plugin.tell` en orden, así que por esa vía la página usa su propia pausa para dejar pasar las órdenes de la persona.
- `engine/src/browser.rs` y `engine/src/lib.rs` usan `tabsSeen` y `tabsKey` para omitir la lista de pestañas cuando coincide con la que tiene la página. En ese formato compacto, `n` acompaña a una imagen nueva. El sonido, el control, la actividad del bot y los avisos se siguen informando en cada respuesta. El programa también mueve los datos JPEG ya recibidos en CDP y la respuesta JSON al serializarlos, evitando copias del fotograma.
- `src/browsing.svelte.ts` junta durante 12 ms los movimientos del puntero sin pulsar. Los clics y las teclas conservan su orden y pueden adelantar el envío del lote. La rueda solo se agrupa en la misma posición y con los mismos modificadores, respetando las inversiones de dirección y el límite de desplazamiento de CDP. Con `brief`, `engine/src/lib.rs` confirma `input` sin repetir la lista de pestañas ni el estado que la página descartaba.
- `NOTAS-CODEX.md` recoge el alcance, las pruebas y la medición pendiente.

## Compatibilidad y verificación local

Una página anterior recibe las respuestas habituales de `frame` e `input`. Una página nueva con un programa anterior acepta el estado completo aunque falten las claves nuevas. Las pruebas unitarias de Rust cubren el formato anterior, la respuesta compacta, y cuándo un fotograma o un cambio de pestañas permite responder. La página se probó con respuestas simuladas del formato anterior, del compacto y del puente, incluido el orden del ratón y la interrupción de la pausa por un clic.

- `bunx --no-install svelte-check --tsconfig ./tsconfig.json` pasó con 0 errores y 0 advertencias.
- `bunx --no-install vite build --bypass-lock` compiló la página.
- `cargo check --manifest-path engine/Cargo.toml` y `cargo test --manifest-path engine/Cargo.toml` pasaron en modo sin red. Rust ejecutó 10 pruebas.

## Sin calibrar y pendiente

Desde aquí no se pudo medir contra el equipo real. Quedan por verificar el flujo completo de botzcore y CDP con las dos combinaciones de versiones, el tiempo entre un clic y su imagen, la fluidez al desplazarse, y el consumo de red y CPU. Las pruebas locales usaron datos simulados, sin abrir un navegador ni arrancar un servidor.

La adaptación del JPEG y del screencast a la latencia queda sin calibrar. El punto de partida sigue siendo JPEG a calidad 60, 1280 × 800 y todos los fotogramas de CDP. Antes de cambiar esos valores falta medir la legibilidad del texto y el ahorro con enlaces de 200–400 ms. La tarea no añadió selectores ni adaptadores para sitios reales.
