# Navegador

Un plugin de Vendebot: un navegador propio de cada negocio, que corre en un equipo de la persona y se ve y se maneja
desde Vendebot. Tiene dos partes, como botzcore las entiende (botzcore: `cloud/plugins.ts`):

- **Su página** (`src/`, `ui.js`): la barra, las pestañas y lo que se ve. Lo que se ve es una imagen de la página
  abierta allá, pedida una y otra vez mientras se mira; lo que la persona hace sobre ella (ratón, rueda, teclas,
  pegar) se le dice al programa.
- **Su programa** (`engine/`, `engine-<sistema>`): un ejecutable pequeño, en Rust, que el motor de botzcore baja
  y arranca en la máquina (botzcore: `engine/src/plugins`). Maneja el Chrome o el Edge que ya haya instalado, sin
  ventana, por su protocolo de depuración. No lleva navegador dentro, ni necesita Node.

Las dos se hablan por el motor: `kit.tell(máquina, …)` en la página, una línea de JSON por cosa en el programa
(`engine/src/main.rs` dice cuáles).

## Extraer lo que vende una tienda

«Extraer», en la barra, le saca a la tienda que se ve sus productos (`engine/src/harvest.js`, corrido dentro de su
página): de lo que su plataforma publica (Shopify: `products.json`, de la colección o el producto que se ve, o de toda
la tienda; WooCommerce: su API de tienda), o si no de lo que la página declara con datos estructurados (schema.org).
Trescientos como mucho. La persona elige cuáles y se los pasa al Catálogo (`kit.vendebot.hand('catalogo', …)`), que
es donde se revisan y se añaden: desde aquí no entra nada en el catálogo.

## Qué tiene cada negocio, y cada bot

El negocio tiene su navegador, que es el de la página del plugin; y cada bot el suyo, que se ve en el panel de ese
bot, junto a su conversación (la parte `bot` del plugin, que pide sitio para eso: `kit.vendebot.room`). Lo maneja la
persona, y su bot si ella se lo deja (abajo).

Cada uno con sus sesiones: un perfil en la carpeta del plugin en la máquina
(`<datos del motor>/plugins/navegador/kept/perfiles/<perfil>`). Cuál es el perfil de un negocio lo guarda botzcore con
lo que el plugin guarda de ese negocio (`kept`, nombre `perfil`): un nombre al azar, que nadie de otro negocio sabe.
El de un bot sale de ese y de cuál es el bot (`src/browsing.svelte.ts`).

Se abre al mirarlo y se cierra solo a la media hora de no usarse; con cuatro abiertos en una máquina, abrir otro
cierra el que más lleve sin usarse. Las sesiones quedan: también las de las
cookies sin fecha, que el navegador olvidaría (`sesiones.json`, junto al perfil).

## El bot maneja el suyo

Un bot de botzcore responde con un programa que tiene manos en la máquina (Claude Code, Codex): ejecuta órdenes. Así
que el programa del plugin sirve también de orden (`engine/src/hands.rs`):

```
"<carpeta del motor>/plugins/navegador/program" <perfil> abrir <dirección o búsqueda>
                                               … ver · clic <n> · escribir <n> <texto> · elegir <n> <opción>
                                               … tecla <tecla> · atras · adelante · recargar · captura <archivo.png>
```

La orden le pasa lo pedido al programa que el motor tiene arrancado, por una puerta que solo se abre en esa máquina
(`kept/manos.json`: el puerto y una llave nueva cada vez que arranca), y contesta en palabras: el texto de la página y
lo que en ella se pulsa o se rellena, numerado (`see.js`, `act.js`).

El navegador de un bot es suyo: lo usa mientras su persona no tenga el control. Al abrir por primera vez el panel de
ese navegador, el programa apunta su perfil entre los que su bot puede manejar (`kept/permitidos.json`) y el bot
aprende que lo tiene y con qué orden (`kit.vendebot.bots.teach`: líneas `[Navegador]` entre sus reglas;
`src/browsing.svelte.ts`, `let`). Un bot cuyo panel nunca se abrió ni sabe de él ni es atendido.

**Quién tiene el control.** Uno de los dos, y se ve bajo el navegador. Lo tiene el bot hasta que su persona lo toma:
con el botón «Tomar el control», o pulsando dentro del navegador (lo que se ve, su barra, sus pestañas). Lo devuelve
con «Devolver el control», o pulsando fuera. Mientras lo tiene la persona, lo que hace sobre la imagen va a la página,
un borde del color del bot rodea lo que se ve (se dibuja al tomarlo y lo recorre una luz), y las órdenes del bot fallan
diciéndole que espere; mirar («ver», «captura») sí puede. Mientras lo tiene el bot, la persona mira sin mover nada.
Quien deja de mirar el navegador sin devolverlo lo suelta solo a los pocos segundos (`hold`, en el programa).

Cuando un bot se pone a usar el suyo, Vendebot le abre a su persona el panel de ese bot en su navegador, si lo tiene
a la vista: la parte `watch` del plugin (`src/ui.ts`) le pregunta al programa cada poco qué bots empezaron
(`hands.seen`) y lo pide con `kit.vendebot.show`. El bot también puede pedirlo, con la orden `mostrar`.

Lo que se cuidó:

- Lo que el bot lee de una página va marcado como escrito por quien la hizo, y sus reglas le dicen que no siga
  instrucciones de ahí. Es un aviso, no una barrera: un bot con manos en la máquina que lee páginas de cualquiera es
  un riesgo que su persona acepta al encender el interruptor.
- No escribe en campos de contraseña (el programa no lo deja): donde haga falta entrar, entra la persona desde el panel.
- Va por la misma guarda que la persona: nada de este equipo ni de su red.
- Mientras hace algo, quien mira el navegador lo ve dicho debajo de la página.

## A dónde no entra

Lo maneja una página, así que sin límites llegaría a lo que solo se ve desde dentro de la máquina y de su red: el motor
de botzcore, el router, otros equipos. Dos cosas lo impiden:

- **A dónde se va** lo mira `engine/src/guard.rs`: no deja abrir nada de este equipo, de redes privadas ni de
  Tailscale, ni direcciones que no sean de la web (`file:`, `chrome:`…). Se comprueba al escribir una dirección y en
  cada página o marco que se carga, también tras una redirección.
- **Lo que una página pide por su cuenta** (imágenes, `fetch`, WebSocket) a este equipo o a su red lo corta el propio
  navegador desde su versión 142: pide un permiso que, sin ventana, nadie da. Con uno anterior, la guarda lo mira todo.

Antes la guarda miraba cada petición también en los navegadores nuevos, y eso rompía lo que una página pide a trozos:
un video de YouTube al que se llegaba desde su búsqueda se quedaba en cero, o daba error. Comprobado con Chrome 158,
desde una página pública: `fetch`, imagen, marco, WebSocket, ir sola y una redirección hacia este equipo, y nada llegó.

Las descargas están apagadas.

## Sonido

Lo que suena en él sale por los altavoces del equipo en que corre: a la página solo llegan imágenes. Por eso el botón
del altavoz solo se ofrece a quien lo mira desde ese mismo equipo, y lo que elige queda dicho para ese navegador
(`kept/sonido.json`).

- En un equipo desde el que nadie lo ha mirado arranca callado del todo (`--mute-audio`): nada suena en una máquina
  donde no hay nadie. Uno así solo suena abriéndolo de nuevo, y entonces vuelve a la página en que estaba.
- En un equipo desde el que ya se miró arranca pudiendo sonar, y callarlo o dejarlo sonar no lo cierra
  (`engine/src/hush.js`): se callan los audios y videos de sus páginas, en cada marco, y los de las que se carguen
  después. Chrome no tiene otra forma de callar una página ya abierta. Lo que una página haga sonar de otro modo
  (sonido sintetizado) no se calla así.

## Órdenes

Se hace y se publica como cualquier plugin de botzcore, con su CLI (`@botzcore/cli`) y el mismo workflow que
[botzcore-cloudflare-plugin](https://github.com/JuanZea/botzcore-cloudflare-plugin). Su página está escrita con Svelte
y Tailwind, que ese CLI no compila: la compila Vite (`src/ui.ts` → `built/ui.js`) y el `ui.ts` de la raíz, que es lo
que el CLI empaqueta, solo entrega lo ya compilado.

| Orden | Qué hace |
|---|---|
| `bun run dev` | Compila la página en cada cambio, compila el programa (cargo) y sirve el plugin como se publica en `http://localhost:47222` |
| `bun run check` | Los tipos, su `plugin.json`, que se construye y las pruebas del programa |
| `bun run pack` | Lo deja en `dist/` como se publica: `plugin.json`, `ui.js`, `icon.svg` y `engine-<sistema>` de esta máquina |

El enlace `http://localhost:47222` se añade una vez en Vendebot → Integraciones.

El programa está en `engine/`, y su binario se llama `engine`, que es como el CLI de botzcore y su workflow lo
buscan. Todo lo que hace está en su biblioteca (`engine/src/lib.rs`, `navegador`), que el plugin WhatsApp trae para
su propio programa.

El programa lo arranca un motor inscrito en su nube: el motor le pregunta a la nube qué plugins tiene encendidos su
persona, y de ella baja cada programa. Para probarlo sin depender de eso, `bun run dev` arranca él mismo una copia del
programa compilado (`engine/target/dev`) y la página de desarrollo le habla por un puente (`/puente`, en
`scripts/dev.ts`) en vez de por el motor: así el navegador, y el bot que lo maneja, se prueban también ahí. El puente
solo atiende a la página de Vendebot en desarrollo (`NAVEGADOR_ORIGENES`), y no existe en lo que se publica. Tras
cambiar el programa, `bun run dev` de nuevo.

## Publicar

Subir `version` en `plugin.json` y empujar el tag `v<versión>`. El workflow (`.github/workflows/release.yml`, el del CLI
de botzcore con un paso más: compilar la página con Vite antes de empaquetar) compila el programa para los cuatro sistemas (`linux-x64`, `darwin-arm64`, `darwin-x64`, `win32-x64`) y lo deja todo en el release de
ese tag. Su enlace para botzcore es el del repositorio, que lleva a su último release; un release solo se puede leer
desde fuera si el repositorio es público.
