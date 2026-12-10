import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, watch } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

// Para trabajar en él: Vite compila la página cada vez que cambia algo (built/ui.js), el CLI de botzcore empaqueta el
// plugin como se publica (`botzcore plugin pack`: dist/, con su plugin.json y su programa para esta máquina, que
// compila con cargo) y aquí se sirve dist/ en este equipo. Ese enlace (http://localhost:<puerto>) se añade una vez en
// Vendebot → Integraciones: la nube local de botzcore acepta http solo para la propia máquina, y vuelve a leer el
// enlace cada medio minuto.
//
// No se usa `botzcore plugin dev`: vigila la carpeta entera y en Windows no reconoce su propio dist/ (lo compara con
// «/» y aquí las rutas llevan «\»), así que se empaqueta a sí mismo sin parar.
//
//   PORT=<puerto>   dónde se sirve, si no es el 47222

const root = resolve(import.meta.dirname, '..');
const port = Number(process.env.PORT ?? 47222);
const bun = process.execPath;
const built = join(root, 'built');
const dist = join(root, 'dist');
const exe = process.platform === 'win32' ? '.exe' : '';
/** El programa, como lo deja cargo (`engine`, que es como lo busca el CLI). */
const program = join(root, 'engine/target/release', `engine${exe}`);

// Para probarlo aquí sin depender de que el motor de botzcore arranque el programa, se arranca en este equipo y la
// página de desarrollo le habla por un puente, en vez de por el motor. Solo se atiende a la página de Vendebot en
// desarrollo (NAVEGADOR_ORIGENES, separados por comas). Se arranca una copia del programa, para que compilarlo de
// nuevo no choque con el que corre; un bot al que se le deje el navegador recibe la ruta de esa copia como su orden
// (engine/src/hands.rs).
const origins = (process.env.NAVEGADOR_ORIGENES ?? 'http://vendebot.botzcore.localhost:8788').split(',').map((one) => one.trim());
const running = join(root, 'engine/target/dev', `navegador${exe}`);
const bridged = { ...process.env, NAVEGADOR_PUENTE: `http://127.0.0.1:${port}/puente` };

/** Lo empaqueta como se publica, de lo que Vite dejó compilado, con el programa de esta máquina. */
function pack() {
	const packed = spawnSync(bun, ['x', 'botzcore', 'plugin', 'pack'], { cwd: root, encoding: 'utf8' });
	console.log(`${new Date().toLocaleTimeString()} ${(packed.stdout || packed.stderr).trim().split('\n').at(-1)}`);
}

// Una vez antes de servir, para que haya qué empaquetar y qué arrancar desde el principio.
const first = spawnSync(bun, ['x', 'vite', 'build'], { cwd: root, stdio: 'inherit', env: bridged });
if (first.status !== 0) process.exit(first.status ?? 1);
pack();

let told: ((said: unknown) => Promise<unknown>) | undefined;
if (existsSync(program)) {
	mkdirSync(join(dirname(running), 'kept'), { recursive: true });
	try {
		copyFileSync(program, running);
	} catch {
		// Otro `bun run dev` lo tiene abierto: se usa el que haya.
	}
	const child = spawn(running, [], { env: { ...process.env, BOTZCORE_PLUGIN_FOLDER: join(dirname(running), 'kept') }, stdio: ['pipe', 'pipe', 'inherit'] });
	const waiting = new Map<number, (answered: unknown) => void>();
	let [next, read] = [1, ''];
	child.stdout.on('data', (chunk) => {
		read += chunk;
		for (let at = read.indexOf('\n'); at >= 0; at = read.indexOf('\n')) {
			const line = read.slice(0, at);
			read = read.slice(at + 1);
			try {
				const { id, said } = JSON.parse(line) as { id: number; said: unknown };
				waiting.get(id)?.(said);
				waiting.delete(id);
			} catch {
				// Lo que no es una respuesta, se deja pasar.
			}
		}
	});
	told = (said) =>
		new Promise((answered) => {
			const id = next++;
			waiting.set(id, answered);
			child.stdin.write(`${JSON.stringify({ id, said })}\n`);
		});
	process.on('exit', () => child.kill());
} else {
	console.log('El programa no se compiló (hace falta cargo): la página dirá que no contesta.');
}

const building = spawn(bun, ['x', 'vite', 'build', '--watch'], { cwd: root, stdio: 'inherit', env: bridged });
building.on('exit', (code) => process.exit(code ?? 1));

// Cada ui.js nuevo de Vite, empaquetado: una vez por compilación, aunque el archivo se escriba a trozos.
let pending: ReturnType<typeof setTimeout> | undefined;
watch(built, (_, name) => {
	if (name !== 'ui.js') return;
	clearTimeout(pending);
	pending = setTimeout(() => existsSync(join(built, 'ui.js')) && pack(), 300);
});

Bun.serve({
	port,
	hostname: '127.0.0.1',
	async fetch(request) {
		const name = new URL(request.url).pathname.split('/').filter(Boolean).join('/');
		// El puente: solo para la página de Vendebot en desarrollo, que es quien lo usa.
		if (name === 'puente') {
			const origin = request.headers.get('origin') ?? '';
			if (!origins.includes(origin)) return new Response(null, { status: 403 });
			const allowed = { 'access-control-allow-origin': origin, 'access-control-allow-headers': 'content-type', 'access-control-allow-private-network': 'true', vary: 'origin', 'cache-control': 'no-store' };
			if (request.method !== 'POST') return new Response(null, { headers: allowed });
			if (!told) return new Response(null, { status: 503, headers: allowed });
			return Response.json(await told(await request.json().catch(() => ({}))), { headers: allowed });
		}
		const headers = { 'access-control-allow-origin': '*', 'cache-control': 'no-store' };
		const file = Bun.file(join(dist, name));
		// Solo lo publicado, que es plano: nada fuera de dist/.
		if (!/^[\w.-]+$/.test(name) || !(await file.exists())) return new Response(null, { status: 404, headers });
		return new Response(file, { headers });
	}
});
console.log(`Navegador en http://localhost:${port}`);
