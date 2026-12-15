//! El navegador de un negocio: el Chrome o el Edge de esta máquina, sin ventana, con una carpeta propia donde guarda
//! sus sesiones (su perfil). La persona lo ve por las imágenes que él mismo da de su pestaña (`frame`) y lo maneja
//! con lo que hace sobre ellas (`input`); lo que pide a la red pasa antes por la guarda (guard.rs).

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Notify;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::cdp::{Cdp, Event};
use crate::guard::{self, Guard};

/// El tamaño de lo que se ve, en puntos: el de las imágenes y el de lo que la persona señala sobre ellas.
pub const WIDTH: u32 = 1280;
pub const HEIGHT: u32 = 800;
/// Cuántas líneas se guardan de lo último que el navegador escribe de sí mismo.
const SAID: usize = 40;
/// Cuántas pestañas a la vez: la que se abre de más se cierra.
const MOST_TABS: usize = 8;
/// Cuánto después de la última imagen pedida se sigue teniendo a alguien por mirando.
const WATCHED: Duration = Duration::from_secs(8);
/// Cuánto sin que nadie lo use ni lo mire hasta que se cierra solo. Sus sesiones quedan en su carpeta.
const IDLE: Duration = Duration::from_secs(30 * 60);

/// Un navegador hallado en esta máquina.
pub struct Found {
    pub name: &'static str,
    pub path: PathBuf,
}

/// El navegador con que se trabaja aquí: Chrome, o si no Edge, o Chromium, donde cada uno se instala.
pub fn found() -> Option<Found> {
    let env = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let mut places: Vec<(&'static str, PathBuf)> = Vec::new();
    if let Some(path) = env("NAVEGADOR_BROWSER") {
        places.push(("Chrome", path));
    }
    if cfg!(windows) {
        let roots = [env("ProgramFiles"), env("ProgramFiles(x86)"), env("LocalAppData")];
        for (name, under) in [("Google Chrome", "Google/Chrome/Application/chrome.exe"), ("Microsoft Edge", "Microsoft/Edge/Application/msedge.exe"), ("Chromium", "Chromium/Application/chrome.exe")] {
            places.extend(roots.iter().flatten().map(|root| (name, root.join(under))));
        }
    } else if cfg!(target_os = "macos") {
        for name in ["Google Chrome", "Microsoft Edge", "Chromium"] {
            places.push((name, PathBuf::from(format!("/Applications/{name}.app/Contents/MacOS/{name}"))));
        }
    } else {
        let path = std::env::var_os("PATH").unwrap_or_default();
        for (name, program) in [("Google Chrome", "google-chrome"), ("Google Chrome", "google-chrome-stable"), ("Chromium", "chromium"), ("Chromium", "chromium-browser"), ("Microsoft Edge", "microsoft-edge")] {
            places.extend(std::env::split_paths(&path).map(|folder| (name, folder.join(program))));
        }
    }
    places.into_iter().find(|(_, path)| path.is_file()).map(|(name, path)| Found { name, path })
}

/// Arranca un navegador con esa carpeta, y espera a que diga por dónde se le habla. Donde no llega a abrirse, por qué.
async fn start(found: &Found, folder: &Path, sound: bool) -> Result<(Child, String), String> {
    // Donde el navegador escribe por dónde se le habla, una vez abierto.
    let port = folder.join("DevToolsActivePort");
    let _ = std::fs::remove_file(&port);
    let mut command = Command::new(&found.path);
    command
        // Sin ventana, un video no arranca al pulsarlo si no se le deja empezar por sí solo: se queda en cero, o falla.
        .args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--lang=es", "--disable-features=Translate,MediaRouter"])
        // Lo que suena, suena en esta máquina: callado, mientras quien lo mira no diga otra cosa (`sound`).
        .args(if sound { None } else { Some("--mute-audio") })
        .arg(format!("--window-size={WIDTH},{HEIGHT}"))
        .arg(format!("--user-data-dir={}", folder.display()))
        .arg("about:blank")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // sin ventana de consola
    // En Linux nada ata lo que un programa arranca a su vida (en Windows lo hace su trabajo, lib.rs `bound`): se le pide
    // al sistema que cierre el navegador si este programa muere de golpe, que es como el motor lo para. Sin esto queda
    // suelto, con la carpeta tomada, y el siguiente que se abre con ella no abre nada.
    #[cfg(target_os = "linux")]
    // SAFETY: entre el fork y el exec solo se hace una llamada del sistema, que no reserva memoria ni toma cerrojos.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong);
            Ok(())
        });
    }
    let mut child = command.spawn().map_err(|wrong| format!("No se pudo abrir {}: {wrong}", found.name))?;
    // Lo último que el navegador escribe de sí mismo: si no llega a abrirse, ahí dice por qué. Se le lee hasta que
    // se cierra, para que nunca se quede esperando a que alguien lo lea.
    let said: Arc<Mutex<VecDeque<String>>> = Arc::default();
    if let Some(stderr) = child.stderr.take() {
        let said = said.clone();
        tokio::spawn(async move {
            let mut from = BufReader::new(stderr);
            let mut line = Vec::new();
            while matches!(from.read_until(b'\n', &mut line).await, Ok(read) if read > 0) {
                let text = String::from_utf8_lossy(&line).trim().to_owned();
                line.clear();
                if text.is_empty() {
                    continue;
                }
                let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
                if said.len() == SAID {
                    said.pop_front();
                }
                said.push_back(text);
            }
        });
    }
    let began = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(&port) {
            let mut lines = text.lines();
            if let (Some(port), Some(path)) = (lines.next(), lines.next()) {
                return Ok((child, format!("ws://127.0.0.1:{port}{path}")));
            }
        }
        let ended = matches!(child.try_wait(), Ok(Some(_)));
        if ended || began.elapsed() > Duration::from_secs(25) {
            let _ = child.start_kill();
            // Lo que escribió al cerrarse puede estar todavía de camino.
            tokio::time::sleep(Duration::from_millis(200)).await;
            let said: Vec<String> = said.lock().unwrap_or_else(PoisonError::into_inner).iter().cloned().collect();
            // Entero, a lo que escribe el motor de esta máquina; a la persona, lo que se entiende de ello.
            eprintln!("navegador: {} no llegó a abrirse ({}), con la carpeta {}", found.name, if ended { "se cerró solo" } else { "no respondió" }, folder.display());
            for line in &said {
                eprintln!("navegador: {}: {line}", found.name);
            }
            return Err(unopened(found.name, &said, folder));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Suelta la carpeta de un navegador que otro tiene tomada, y dice si había algo que soltar. Quien la tiene lo deja
/// escrito en ella, en un enlace que dice «equipo-proceso»: si es un navegador de este equipo abierto con esta carpeta
/// (el que quedó suelto de un programa que murió de golpe), se cierra; si ya no existe, o es de otro equipo del que se
/// trajo la carpeta, solo se quita la marca. Un navegador que encuentra su carpeta tomada no abre nada: le pasa el
/// encargo al que la tiene, y se cierra al instante.
#[cfg(unix)]
async fn free(folder: &Path) -> bool {
    let Ok(held) = std::fs::read_link(folder.join("SingletonLock")) else { return false };
    let pid = held.to_string_lossy().rsplit('-').next().and_then(|pid| pid.parse::<u32>().ok()).filter(|pid| *pid > 1);
    if let Some(pid) = pid
        && holds(pid, folder).await
    {
        eprintln!("navegador: un navegador de antes (proceso {pid}) tenía tomada la carpeta {}, y se cierra", folder.display());
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().await;
        // Hasta que se va de verdad: su carpeta no se suelta antes.
        for _ in 0..40 {
            if !holds(pid, folder).await {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    for name in ["SingletonLock", "SingletonSocket", "SingletonCookie"] {
        let _ = std::fs::remove_file(folder.join(name));
    }
    true
}

/// En Windows mueren con este programa (lib.rs, `bound`), pero no siempre: donde el sistema no deja atarlos, queda
/// alguno suelto. Quien tiene la carpeta tomada se busca por la orden con que se abrió, que la nombra, y se cierra.
#[cfg(windows)]
async fn free(folder: &Path) -> bool {
    if !in_use(folder) {
        return false;
    }
    eprintln!("navegador: un navegador de antes tenía tomada la carpeta {}, y se cierra", folder.display());
    // La carpeta se le dice aparte de la orden, para que nada de su nombre se lea como parte de ella.
    let script = "$f = $env:NAVEGADOR_CARPETA.Replace('/', '\\').ToLower(); Get-CimInstance Win32_Process -Filter \"Name='chrome.exe' OR Name='msedge.exe'\" | Where-Object { $_.CommandLine -and $_.CommandLine.Contains('--user-data-dir') -and $_.CommandLine.Replace('/', '\\').ToLower().Contains($f) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";
    let _ = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("NAVEGADOR_CARPETA", folder.display().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .status()
        .await;
    // Hasta que la suelta de verdad.
    for _ in 0..40 {
        if !in_use(folder) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    true
}

#[cfg(not(any(unix, windows)))]
async fn free(_folder: &Path) -> bool {
    false
}

/// Si ese proceso es un navegador abierto con esa carpeta: su número pudo pasar a ser de otro programa, que no se toca.
#[cfg(unix)]
async fn holds(pid: u32, folder: &Path) -> bool {
    let wanted = format!("--user-data-dir={}", folder.display());
    // En Linux, lo que el sistema dice de cada proceso; donde no lo dice así (macOS), se le pregunta a `ps`.
    let args = match std::fs::read(format!("/proc/{pid}/cmdline")) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).replace('\0', " "),
        Err(_) if Path::new("/proc/self/cmdline").exists() => return false,
        Err(_) => match Command::new("ps").args(["-o", "args=", "-p", &pid.to_string()]).stdin(Stdio::null()).stderr(Stdio::null()).output().await {
            Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
            Err(_) => return false,
        },
    };
    args.contains(&wanted)
}

/// Por qué un navegador no llegó a abrirse, según lo último que escribió de sí mismo (`said`): lo que se sabe leer,
/// dicho para su persona; lo demás, tal como él lo dijo.
fn unopened(name: &str, said: &[String], folder: &Path) -> String {
    let has = |text: &str| said.iter().any(|line| line.contains(text));
    let why = if has("Running as root without --no-sandbox") {
        "no arranca con el usuario root. El motor de botzcore tiene que estar instalado con un usuario normal de este equipo.".to_owned()
    } else if has("No usable sandbox") {
        "este equipo no le deja aislar sus páginas. En Ubuntu se arregla instalando Google Chrome con su paquete oficial (.deb).".to_owned()
    } else if let Some(line) = said.iter().find(|line| line.contains("error while loading shared libraries")) {
        let missing = line.split("shared libraries:").nth(1).and_then(|rest| rest.split(':').next()).map(str::trim).unwrap_or_default();
        format!("le falta una pieza del sistema ({missing}). Se arregla instalando Google Chrome con su paquete oficial.")
    } else if has("profile appears to be in use") || (said.is_empty() && in_use(folder)) {
        "su carpeta la tiene abierta otro navegador en este equipo, o se trajo de otro equipo sin cerrarlo antes.".to_owned()
    } else if has("Missing X server") || has("Unable to open X display") {
        "es demasiado antiguo para abrirse sin pantalla. Hay que ponerlo al día.".to_owned()
    } else {
        // Sin lo que cada línea trae delante (`[123:456:0101/…:ERROR:archivo.cc(12)]`), y no más de lo que cabe leer.
        let last = said.iter().rev().find(|line| line.contains("FATAL") || line.contains("ERROR")).or(said.last());
        match last {
            Some(line) => line.rsplit("] ").next().unwrap_or(line).chars().take(240).collect(),
            None => return format!("{name} no llegó a abrirse, y no dijo por qué."),
        }
    };
    format!("{name} no llegó a abrirse: {why}")
}

/// Si la carpeta de un navegador dice estar abierta por otro: él deja ahí un enlace con el equipo y el proceso que la
/// tiene, y el que llega después se cierra sin abrir nada.
#[cfg(unix)]
fn in_use(folder: &Path) -> bool {
    std::fs::symlink_metadata(folder.join("SingletonLock")).is_ok()
}

/// En Windows, lo que deja es un archivo que nadie más puede abrir mientras él lo tiene.
#[cfg(not(unix))]
fn in_use(folder: &Path) -> bool {
    let lock = folder.join("lockfile");
    lock.exists() && std::fs::OpenOptions::new().write(true).open(lock).is_err()
}

#[derive(Hash)]
struct Tab {
    /// Cómo la conoce el navegador, y la sesión por la que se le habla.
    id: String,
    session: String,
    url: String,
    title: String,
    loading: bool,
}

struct State {
    tabs: Vec<Tab>,
    /// La pestaña que se ve y se maneja.
    active: Option<String>,
    /// La pestaña que está dando imágenes ahora.
    cast: Option<String>,
    /// La última imagen (JPEG, en base64) y su número: cada una, uno más.
    frame: Option<(u64, String)>,
    n: u64,
    touched: Instant,
    /// Cuándo se pidió la última imagen: nunca, mientras nadie haya mirado.
    watched: Option<Instant>,
    /// Lo último que no se dejó abrir, para decírselo a la persona.
    note: Option<String>,
    /// Cuándo hizo algo en él su bot por última vez.
    hand: Option<Instant>,
    /// Cada cosa abierta a la que se le habla (pestañas y marcos de otro sitio), y con qué se le dijo que calle lo que
    /// cargue, si se le dijo (`hush`).
    sessions: HashMap<String, Option<String>>,
}

impl State {
    fn session(&self, tab: &str) -> Option<String> {
        self.tabs.iter().find(|one| one.id == tab).map(|one| one.session.clone())
    }
    fn active_session(&self) -> Option<String> {
        self.active.as_deref().and_then(|tab| self.session(tab))
    }

    fn visible_frame(&self) -> Option<&(u64, String)> {
        self.frame.as_ref().filter(|_| self.cast == self.active)
    }

    fn said_tabs(&self) -> Value {
        Value::Array(self.tabs.iter().map(|tab| json!({ "id": tab.id, "url": tab.url, "title": tab.title, "loading": tab.loading, "active": self.active.as_deref() == Some(&tab.id) })).collect())
    }

    fn tabs_key(&self) -> String {
        // Lo puede devolver cualquiera que esté mirando, sin que el programa lleve una cuenta por persona.
        let mut hash = DefaultHasher::new();
        (&self.tabs, &self.active).hash(&mut hash);
        format!("{:016x}", hash.finish())
    }

    fn frame_ready(&self, seen: Option<u64>, tabs_seen: Option<&str>) -> bool {
        self.visible_frame().is_some_and(|(n, _)| seen.is_none_or(|seen| *n > seen))
            || tabs_seen.is_some_and(|key| key != self.tabs_key())
    }

    fn add_frame(&self, said: &mut Value, seen: u64, tabs_seen: Option<&str>) {
        let key = tabs_seen.map(|_| self.tabs_key());
        if tabs_seen.is_none() || key.as_deref() != tabs_seen {
            said["tabs"] = self.said_tabs();
        }
        if let Some(key) = key {
            said["tabsKey"] = Value::String(key);
        }
        if let Some((n, image)) = self.visible_frame() {
            if tabs_seen.is_none() || *n > seen {
                said["n"] = json!(n);
            }
            if *n > seen {
                said["image"] = json!(image);
            }
        }
    }
}

pub struct Browser {
    cdp: Arc<Cdp>,
    state: Mutex<State>,
    /// De uno en uno: cambiar qué pestaña da imágenes.
    casting: tokio::sync::Mutex<()>,
    /// Despierta a quienes esperan una imagen o un cambio de pestañas, sin tener que preguntar cada poco.
    frames: Notify,
    child: Mutex<Option<Child>>,
    /// Como quién se presenta a las páginas: el navegador que es, y no «sin ventana», que muchas rechazan.
    agent: Value,
    /// Qué de lo que pide una página pasa antes por la guarda (`dress`).
    watched: Value,
    guard: Arc<Guard>,
    folder: PathBuf,
    /// Si puede sonar: arrancado sin callar. Uno arrancado callado no suena hasta que se abre de nuevo.
    pub audible: bool,
    /// Si, pudiendo sonar, se le calló lo que suena en sus páginas (`hush`): eso se cambia sin cerrarlo.
    hushed: AtomicBool,
    /// Si su persona tomó el control: mientras lo tiene, su bot no hace nada en él (`held`).
    holding: AtomicBool,
    /// Cerrado, o cerrándose.
    gone: AtomicBool,
}

impl Browser {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn gone(&self) -> bool {
        self.gone.load(Ordering::Relaxed)
    }

    /// Cuánto hace que nadie lo usa: nada, mientras alguien lo mira.
    pub fn unused(&self) -> Option<Duration> {
        let state = self.state();
        if state.watched.is_some_and(|at| at.elapsed() < WATCHED) { None } else { Some(state.touched.elapsed()) }
    }

    /// Abre el navegador de esa carpeta, y espera a que tenga su primera pestaña.
    pub async fn launch(folder: PathBuf, guard: Arc<Guard>, sound: bool) -> Result<Arc<Self>, String> {
        let found = found().ok_or("En esta máquina no hay Chrome ni Edge: instala uno para usar el navegador.")?;
        std::fs::create_dir_all(&folder).map_err(|_| "No se pudo crear la carpeta del navegador.")?;
        // Si su carpeta quedó tomada por uno de antes, se suelta primero: el que arranca con ella tomada no abre nada.
        free(&folder).await;
        let (child, at) = match start(&found, &folder, sound).await {
            Ok(started) => started,
            // Pudo tomarla otro entre tanto: se suelta, y una vez más. Sin nada que soltar, es lo que dijo.
            Err(wrong) => {
                if !free(&folder).await {
                    return Err(wrong);
                }
                start(&found, &folder, sound).await?
            }
        };
        let (cdp, events) = Cdp::connect(&at).await.map_err(|wrong| format!("No se pudo hablar con {}: {wrong}", found.name))?;
        let version = cdp.send(None, "Browser.getVersion", json!({})).await?;
        let full = version["product"].as_str().and_then(|product| product.split('/').nth(1)).unwrap_or("140.0.0.0").to_owned();
        let major = full.split('.').next().unwrap_or("140").to_owned();
        let brands = |version: &str| json!([{ "brand": "Chromium", "version": version }, { "brand": found.name, "version": version }, { "brand": "Not?A_Brand", "version": "99" }]);
        // Lo que una página pide de este equipo o de su red lo corta el propio navegador desde su versión 142 (no hay
        // quien le dé permiso, sin ventana): ahí la guarda mira solo a dónde se va, la página y sus marcos, que es lo
        // que él no corta. Mirarlo todo hace fallar lo que una página pide a trozos, como un video. En uno anterior, todo.
        let watched = if major.parse::<u32>().is_ok_and(|major| major >= 142) { json!([{ "urlPattern": "*", "resourceType": "Document" }]) } else { json!([{ "urlPattern": "*" }]) };
        let agent = json!({
            "userAgent": version["userAgent"].as_str().unwrap_or_default().replace("HeadlessChrome", "Chrome"),
            "acceptLanguage": "es-419,es,en",
            "userAgentMetadata": {
                "brands": brands(&major),
                "fullVersionList": brands(&full),
                "platform": if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "macOS" } else { "Linux" },
                "platformVersion": if cfg!(windows) { "15.0.0" } else { "" },
                "architecture": if cfg!(target_arch = "aarch64") { "arm" } else { "x86" },
                "bitness": "64",
                "model": "",
                "mobile": false
            }
        });
        let browser = Arc::new(Self {
            cdp,
            state: Mutex::new(State { tabs: Vec::new(), active: None, cast: None, frame: None, n: 0, touched: Instant::now(), watched: None, note: None, hand: None, sessions: HashMap::new() }),
            casting: tokio::sync::Mutex::new(()),
            frames: Notify::new(),
            child: Mutex::new(Some(child)),
            agent,
            watched,
            guard,
            folder,
            audible: sound,
            hushed: AtomicBool::new(false),
            holding: AtomicBool::new(false),
            gone: AtomicBool::new(false),
        });
        tokio::spawn(browser.clone().attend(events));
        let _ = browser.cdp.send(None, "Browser.setDownloadBehavior", json!({ "behavior": "deny" })).await;
        browser.restore().await;
        browser.cdp.send(None, "Target.setDiscoverTargets", json!({ "discover": true })).await?;
        // Cada pestaña nueva espera, antes de pedir nada, a que se le ponga lo suyo (`dress`).
        browser.cdp.send(None, "Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true })).await?;
        for _ in 0..50 {
            if browser.state().active.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        tokio::spawn(browser.clone().tend());
        eprintln!("navegador: abierto {} {full}", found.name);
        Ok(browser)
    }

    /// Lo que el navegador va avisando, mientras viva.
    async fn attend(self: Arc<Self>, mut events: UnboundedReceiver<Event>) {
        while let Some(event) = events.recv().await {
            self.heard(event);
        }
        self.gone.store(true, Ordering::Relaxed);
        self.frames.notify_waiters();
        // Sin por dónde hablarle no sirve de nada, aunque siga ahí: se cierra ya, que con su carpeta tomada no se abre otro.
        let child = self.child.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(mut child) = child {
            let _ = child.kill().await;
        }
    }

    /// Cada poco: deja de pedir imágenes si nadie mira, guarda sus sesiones, y lo cierra si nadie lo usa.
    async fn tend(self: Arc<Self>) {
        let mut ticks = 0u32;
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            if self.gone() {
                break;
            }
            ticks += 1;
            self.recast().await;
            if ticks.is_multiple_of(20) {
                self.keep().await;
            }
            if self.state().touched.elapsed() > IDLE {
                self.close().await;
                break;
            }
        }
    }

    fn heard(self: &Arc<Self>, event: Event) {
        let Event { session, method, params } = event;
        match method.as_str() {
            "Target.attachedToTarget" => {
                let Some(session) = params["sessionId"].as_str().map(str::to_owned) else { return };
                let info = &params["targetInfo"];
                let page = info["type"] == "page";
                if page {
                    let id = info["targetId"].as_str().unwrap_or_default().to_owned();
                    let crowded = {
                        let mut state = self.state();
                        if state.tabs.len() >= MOST_TABS {
                            true
                        } else {
                            if !state.tabs.iter().any(|one| one.id == id) {
                                let (url, title) = (info["url"].as_str().unwrap_or_default().to_owned(), info["title"].as_str().unwrap_or_default().to_owned());
                                state.tabs.push(Tab { id: id.clone(), session: session.clone(), url, title, loading: false });
                            }
                            state.active = Some(id.clone());
                            false
                        }
                    };
                    if crowded {
                        self.cdp.fire(None, "Target.closeTarget", json!({ "targetId": id }));
                        self.cdp.fire(Some(&session), "Runtime.runIfWaitingForDebugger", json!({}));
                        return;
                    }
                    self.frames.notify_waiters();
                }
                let this = self.clone();
                tokio::spawn(async move {
                    this.dress(&session, page).await;
                    if page {
                        this.recast().await;
                    }
                });
            }
            "Target.detachedFromTarget" => {
                let gone = params["sessionId"].as_str().unwrap_or_default();
                self.state().sessions.remove(gone);
                self.left(|tab| tab.session == gone);
            }
            "Target.targetDestroyed" => {
                let gone = params["targetId"].as_str().unwrap_or_default();
                self.left(|tab| tab.id == gone);
            }
            "Target.targetInfoChanged" => {
                let info = &params["targetInfo"];
                let mut state = self.state();
                if let Some(tab) = state.tabs.iter_mut().find(|one| info["targetId"] == one.id.as_str()) {
                    let (url, title) = (info["url"].as_str().unwrap_or_default(), info["title"].as_str().unwrap_or_default());
                    if (tab.url.as_str(), tab.title.as_str()) != (url, title) {
                        tab.url = url.to_owned();
                        tab.title = title.to_owned();
                        self.frames.notify_waiters();
                    }
                }
            }
            "Page.frameStartedLoading" | "Page.frameStoppedLoading" => {
                let mut state = self.state();
                // El marco principal de una pestaña se llama como ella.
                if let Some(tab) = state.tabs.iter_mut().find(|one| Some(&one.session) == session.as_ref() && params["frameId"] == one.id.as_str()) {
                    let loading = method == "Page.frameStartedLoading";
                    if tab.loading != loading {
                        tab.loading = loading;
                        self.frames.notify_waiters();
                    }
                }
            }
            "Page.screencastFrame" => {
                self.cdp.fire(session.as_deref(), "Page.screencastFrameAck", json!({ "sessionId": params["sessionId"] }));
                let mut state = self.state();
                let mut params = params;
                let casting = state.cast.as_deref().and_then(|tab| state.tabs.iter().find(|one| one.id == tab));
                if casting.is_some_and(|tab| Some(&tab.session) == session.as_ref()) {
                    if let Value::String(image) = params["data"].take() {
                        state.n += 1;
                        state.frame = Some((state.n, image));
                        self.frames.notify_waiters();
                    }
                }
            }
            "Fetch.requestPaused" => {
                let this = self.clone();
                tokio::spawn(async move {
                    match this.guard.allows(params["request"]["url"].as_str().unwrap_or_default()).await {
                        Ok(()) => this.cdp.fire(session.as_deref(), "Fetch.continueRequest", json!({ "requestId": params["requestId"] })),
                        Err(why) => {
                            this.cdp.fire(session.as_deref(), "Fetch.failRequest", json!({ "requestId": params["requestId"], "errorReason": "BlockedByClient" }));
                            // Dicho a la persona solo cuando era la página misma, y no algo que esta pedía.
                            let mut state = this.state();
                            if params["resourceType"] == "Document" && state.tabs.iter().any(|one| Some(&one.session) == session.as_ref() && params["frameId"] == one.id.as_str()) {
                                state.note = Some(why);
                            }
                        }
                    }
                });
            }
            // Sin ventana no hay quien conteste a un aviso de la página, y esta se quedaría parada.
            "Page.javascriptDialogOpening" => {
                let accept = params["type"] == "alert" || params["type"] == "beforeunload";
                self.cdp.fire(session.as_deref(), "Page.handleJavaScriptDialog", json!({ "accept": accept }));
            }
            _ => {}
        }
    }

    /// Una pestaña se cerró: se ve otra, y si no queda ninguna se abre una en blanco.
    fn left(self: &Arc<Self>, which: impl Fn(&Tab) -> bool) {
        let empty = {
            let mut state = self.state();
            let before = state.tabs.len();
            state.tabs.retain(|tab| !which(tab));
            if state.tabs.len() == before {
                return;
            }
            if !state.active.as_ref().is_some_and(|active| state.tabs.iter().any(|tab| &tab.id == active)) {
                state.active = state.tabs.last().map(|tab| tab.id.clone());
            }
            state.tabs.is_empty()
        };
        self.frames.notify_waiters();
        if self.gone() {
            return;
        }
        if empty {
            self.cdp.fire(None, "Target.createTarget", json!({ "url": "about:blank" }));
        }
        let this = self.clone();
        tokio::spawn(async move { this.recast().await });
    }

    /// Lo que se le pone a cada pestaña antes de que pida nada: su tamaño, como quién se presenta, y la guarda.
    async fn dress(&self, session: &str, page: bool) {
        let session = Some(session);
        if page {
            let _ = self.cdp.send(session, "Page.enable", json!({})).await;
            let _ = self.cdp.send(session, "Emulation.setDeviceMetricsOverride", json!({ "width": WIDTH, "height": HEIGHT, "deviceScaleFactor": 1, "mobile": false })).await;
            let _ = self.cdp.send(session, "Emulation.setFocusEmulationEnabled", json!({ "enabled": true })).await;
        }
        let _ = self.cdp.send(session, "Emulation.setUserAgentOverride", self.agent.clone()).await;
        let _ = self.cdp.send(session, "Fetch.enable", json!({ "patterns": self.watched })).await;
        if let Some(session) = session {
            self.state().sessions.entry(session.to_owned()).or_insert(None);
            self.ruled(session).await;
        }
        let _ = self.cdp.send(session, "Runtime.runIfWaitingForDebugger", json!({})).await;
    }

    /// Su persona toma el control, o se lo devuelve a su bot.
    pub fn hold(&self, on: bool) {
        self.holding.store(on, Ordering::Relaxed);
        if on {
            self.state().watched = Some(Instant::now());
        }
    }

    /// Si su persona tiene el control ahora: lo tomó, y sigue mirándolo. Quien se fue sin devolverlo no deja a su bot
    /// esperando: a los pocos segundos de no mirarlo, vuelve a ser del bot.
    fn held_by(&self, state: &State) -> bool {
        self.holding.load(Ordering::Relaxed) && state.watched.is_some_and(|at| at.elapsed() < Duration::from_secs(12))
    }

    pub fn held(&self) -> bool {
        self.held_by(&self.state())
    }

    /// Si se oye lo que suena en él.
    pub fn sounds(&self) -> bool {
        self.audible && !self.hushed.load(Ordering::Relaxed)
    }

    /// Lo que calla, o deja de callar, lo que suena en una página (hush.js).
    fn hushing(muted: bool) -> String {
        format!("({})({muted})", include_str!("hush.js"))
    }

    /// Deja dicho en una de sus sesiones que lo que cargue de ahora en adelante nazca callado, o quita que lo esté.
    async fn ruled(&self, session: &str) {
        let muted = self.hushed.load(Ordering::Relaxed);
        let before = self.state().sessions.get(session).cloned().flatten();
        if let Some(before) = before {
            let _ = self.cdp.send(Some(session), "Page.removeScriptToEvaluateOnNewDocument", json!({ "identifier": before })).await;
        }
        let rule = match muted {
            true => self.cdp.send(Some(session), "Page.addScriptToEvaluateOnNewDocument", json!({ "source": Self::hushing(true), "worldName": "navegador" })).await.ok().and_then(|said| said["identifier"].as_str().map(String::from)),
            false => None,
        };
        if let Some(kept) = self.state().sessions.get_mut(session) {
            *kept = rule;
        }
    }

    /// Calla, o deja de callar, lo que suena en sus páginas, sin cerrarlo: lo que hay abierto ahora, en cada uno de sus
    /// marcos, y lo que se cargue después. Solo sus audios y videos: lo que una página haga sonar de otro modo, no.
    pub async fn hush(&self, muted: bool) {
        self.hushed.store(muted, Ordering::Relaxed);
        let sessions: Vec<String> = self.state().sessions.keys().cloned().collect();
        for session in sessions {
            self.ruled(&session).await;
            let Ok(tree) = self.cdp.send(Some(&session), "Page.getFrameTree", json!({})).await else { continue };
            let mut frames = Vec::new();
            let mut left = vec![&tree["frameTree"]];
            while let Some(one) = left.pop() {
                if let Some(id) = one["frame"]["id"].as_str() {
                    frames.push(id.to_owned());
                }
                left.extend(one["childFrames"].as_array().into_iter().flatten());
            }
            for frame in frames {
                if let Ok(world) = self.cdp.send(Some(&session), "Page.createIsolatedWorld", json!({ "frameId": frame, "worldName": "navegador" })).await {
                    let _ = self.cdp.send(Some(&session), "Runtime.evaluate", json!({ "expression": Self::hushing(muted), "contextId": world["executionContextId"] })).await;
                }
            }
        }
    }

    /// Hace que dé imágenes la pestaña que se ve, mientras alguien mire; y ninguna, cuando nadie.
    async fn recast(&self) {
        let _held = self.casting.lock().await;
        let (old, new) = {
            let mut state = self.state();
            let wanted = if state.watched.is_some_and(|at| at.elapsed() < WATCHED) { state.active.clone() } else { None };
            if state.cast == wanted {
                return;
            }
            let old = state.cast.take().and_then(|tab| state.session(&tab));
            let new = wanted.as_deref().and_then(|tab| state.session(tab));
            state.cast = wanted;
            state.frame = None;
            self.frames.notify_waiters();
            (old, new)
        };
        if let Some(old) = old {
            let _ = self.cdp.send(Some(&old), "Page.stopScreencast", json!({})).await;
        }
        if let Some(new) = new {
            let _ = self.cdp.send(Some(&new), "Page.bringToFront", json!({})).await;
            let _ = self.cdp.send(Some(&new), "Page.startScreencast", json!({ "format": "jpeg", "quality": 60, "maxWidth": WIDTH, "maxHeight": HEIGHT, "everyNthFrame": 1 })).await;
        }
    }

    /// Cómo está: sus pestañas, y lo último que no se dejó abrir.
    pub fn said(&self) -> Value {
        let state = self.state();
        let mut said = self.status(&state);
        said["tabs"] = state.said_tabs();
        said
    }

    fn status(&self, state: &State) -> Value {
        json!({ "note": state.note, "sound": self.sounds(), "held": self.held_by(state), "hand": state.hand.is_some_and(|at| at.elapsed() < Duration::from_secs(8)) })
    }

    async fn wait_frame(&self, seen: Option<u64>, tabs_seen: Option<&str>, wait: Duration) {
        let until = tokio::time::Instant::now() + wait;
        loop {
            // Se escucha antes de mirar el estado, por si llega una imagen justo entre mirarlo y esperar.
            let changed = self.frames.notified();
            if self.gone() || self.state().frame_ready(seen, tabs_seen) {
                return;
            }
            if tokio::time::timeout_at(until, changed).await.is_err() {
                return;
            }
        }
    }

    /// Cómo está, y la imagen de la pestaña que se ve, si hay una posterior a la que quien pregunta ya tiene.
    pub async fn frame(&self, seen: u64, tabs_seen: Option<&str>, wait_ms: u64) -> Value {
        let changed = {
            let mut state = self.state();
            let now = Instant::now();
            state.watched = Some(now);
            state.touched = now;
            state.cast != state.active
        };
        if changed {
            self.recast().await;
        }
        if self.state().visible_frame().is_none() {
            // Una página quieta puede no estrenar el screencast: se le saca una imagen al cabo de un momento.
            self.wait_frame(None, None, Duration::from_millis(400)).await;
            let session = {
                let state = self.state();
                if !self.gone() && state.visible_frame().is_none() { state.active_session() } else { None }
            };
            if let Some(session) = session {
                if let Ok(mut shot) = self.cdp.send(Some(&session), "Page.captureScreenshot", json!({ "format": "jpeg", "quality": 60, "optimizeForSpeed": true })).await {
                    let mut state = self.state();
                    // Si entretanto cambió de pestaña, la captura que llega ya no es de la que se ve.
                    let current = state.cast == state.active && state.active_session().as_ref() == Some(&session);
                    if let (true, Value::String(image)) = (current && state.frame.is_none(), shot["data"].take()) {
                        state.n += 1;
                        state.frame = Some((state.n, image));
                        self.frames.notify_waiters();
                    }
                }
            }
        } else if wait_ms > 0 {
            self.wait_frame(Some(seen), tabs_seen, Duration::from_millis(wait_ms.min(400))).await;
        }
        if self.gone() {
            return json!({ "closed": true });
        }
        // Las pestañas y la imagen salen del mismo estado, aunque la persona cambie de pestaña mientras espera.
        let state = self.state();
        let mut said = self.status(&state);
        state.add_frame(&mut said, seen, tabs_seen);
        said
    }

    fn touched(&self) -> Option<String> {
        let mut state = self.state();
        state.touched = Instant::now();
        state.active_session()
    }

    /// Lo que la persona hace sobre la imagen: el ratón, la rueda, las teclas y lo que pega.
    pub fn input(&self, events: &[Value]) {
        let Some(session) = self.touched() else { return };
        let session = Some(session.as_str());
        let within = |value: &Value, most: u32| value.as_f64().unwrap_or(0.0).clamp(0.0, f64::from(most - 1));
        let short = |value: &Value| value.as_str().filter(|text| text.len() <= 32).unwrap_or_default().to_owned();
        for event in events.iter().take(200) {
            let (x, y) = (within(&event["x"], WIDTH), within(&event["y"], HEIGHT));
            let modifiers = event["mods"].as_u64().unwrap_or(0) & 15;
            let buttons = event["buttons"].as_u64().unwrap_or(0) & 7;
            match event["t"].as_str() {
                Some("move") => {
                    let button = if buttons & 1 != 0 {
                        "left"
                    } else if buttons & 2 != 0 {
                        "right"
                    } else if buttons & 4 != 0 {
                        "middle"
                    } else {
                        "none"
                    };
                    self.cdp.fire(session, "Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": x, "y": y, "button": button, "buttons": buttons, "modifiers": modifiers }));
                }
                Some(kind @ ("down" | "up")) => {
                    let button = match event["button"].as_u64() {
                        Some(1) => "middle",
                        Some(2) => "right",
                        _ => "left",
                    };
                    let clicks = event["clicks"].as_u64().unwrap_or(1).clamp(1, 3);
                    let said = json!({ "type": if kind == "down" { "mousePressed" } else { "mouseReleased" }, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": clicks, "modifiers": modifiers });
                    self.cdp.fire(session, "Input.dispatchMouseEvent", said);
                }
                Some("wheel") => {
                    let turned = |value: &Value| value.as_f64().unwrap_or(0.0).clamp(-3000.0, 3000.0);
                    self.cdp.fire(session, "Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": turned(&event["dx"]), "deltaY": turned(&event["dy"]), "modifiers": modifiers }));
                }
                Some("key") => {
                    let (key, code) = (short(&event["key"]), short(&event["code"]));
                    let virtual_key = event["vk"].as_u64().unwrap_or(0).min(255);
                    let text = event["text"].as_str().filter(|text| !text.is_empty() && text.len() <= 8);
                    let down = event["down"] == true;
                    let kind = if !down {
                        "keyUp"
                    } else if text.is_some() {
                        "keyDown"
                    } else {
                        "rawKeyDown"
                    };
                    let mut said = json!({ "type": kind, "key": key, "code": code, "windowsVirtualKeyCode": virtual_key, "nativeVirtualKeyCode": virtual_key, "modifiers": modifiers, "autoRepeat": event["repeat"] == true });
                    if let (true, Some(text)) = (down, text) {
                        said["text"] = json!(text);
                        said["unmodifiedText"] = json!(text);
                    }
                    self.cdp.fire(session, "Input.dispatchKeyEvent", said);
                }
                Some("text") => {
                    if let Some(text) = event["text"].as_str().filter(|text| !text.is_empty()) {
                        let text: String = text.chars().take(5000).collect();
                        self.cdp.fire(session, "Input.insertText", json!({ "text": text }));
                    }
                }
                _ => {}
            }
        }
    }

    /// Va a lo que la persona escribió en la barra. No espera a que cargue: eso se ve.
    pub async fn goto(&self, typed: &str) -> Result<(), String> {
        let url = guard::typed(typed)?;
        self.guard.allows(&url).await?;
        let session = self.touched().ok_or("El navegador no tiene pestañas.")?;
        self.state().note = None;
        self.cdp.fire(Some(&session), "Page.navigate", json!({ "url": url }));
        Ok(())
    }

    /// Atrás, adelante, recargar o parar, en la pestaña que se ve.
    pub async fn nav(&self, action: &str) -> Result<(), String> {
        let session = self.touched().ok_or("El navegador no tiene pestañas.")?;
        let session = Some(session.as_str());
        self.state().note = None;
        match action {
            "reload" => self.cdp.fire(session, "Page.reload", json!({})),
            "stop" => self.cdp.fire(session, "Page.stopLoading", json!({})),
            "back" | "forward" => {
                let history = self.cdp.send(session, "Page.getNavigationHistory", json!({})).await?;
                let to = history["currentIndex"].as_i64().unwrap_or(0) + if action == "back" { -1 } else { 1 };
                if let Some(entry) = usize::try_from(to).ok().and_then(|to| history["entries"].get(to)) {
                    self.cdp.fire(session, "Page.navigateToHistoryEntry", json!({ "entryId": entry["id"] }));
                }
            }
            _ => return Err("Eso no se le pide al navegador.".into()),
        }
        Ok(())
    }

    /// Abre una pestaña, pasa a ver otra o cierra una.
    pub async fn tab(&self, action: &str, tab: &str) -> Result<(), String> {
        self.touched();
        match action {
            "new" => {
                if self.state().tabs.len() >= MOST_TABS {
                    return Err("Ya hay muchas pestañas abiertas: cierra alguna.".into());
                }
                self.cdp.send(None, "Target.createTarget", json!({ "url": "about:blank" })).await?;
            }
            "select" => {
                {
                    let mut state = self.state();
                    if !state.tabs.iter().any(|one| one.id == tab) {
                        return Err("Esa pestaña ya no está.".into());
                    }
                    state.active = Some(tab.to_owned());
                }
                self.recast().await;
            }
            "close" => {
                if !self.state().tabs.iter().any(|one| one.id == tab) {
                    return Err("Esa pestaña ya no está.".into());
                }
                self.cdp.send(None, "Target.closeTarget", json!({ "targetId": tab })).await?;
            }
            _ => return Err("Eso no se le pide al navegador.".into()),
        }
        Ok(())
    }

    /// Corre algo dentro de la página que se ve, y da lo que resulte.
    /// Corre algo en la página que se ve, y da lo que dé.
    pub async fn evaluated(&self, expression: &str) -> Result<Value, String> {
        let session = self.touched().ok_or("El navegador no tiene pestañas.")?;
        // Lo que tarda (pide cosas a su sitio) se espera: hasta lo que el navegador tarda en contestar.
        let mut answered = self.cdp.send(Some(&session), "Runtime.evaluate", json!({ "expression": expression, "returnByValue": true, "awaitPromise": true })).await?;
        if !answered["exceptionDetails"].is_null() {
            return Err("No se pudo leer esa página.".into());
        }
        Ok(answered["result"]["value"].take())
    }

    /// Lo que la página que se ve dice de sí misma: su texto, sus datos, sus enlaces, sus imágenes (read.js).
    pub async fn read(&self) -> Result<Value, String> {
        self.evaluated(include_str!("read.js")).await
    }

    /// Lo que vende la tienda que se ve, sacado de ella misma: sus productos, y quién es (harvest.js).
    pub async fn harvest(&self) -> Result<Value, String> {
        self.evaluated(include_str!("harvest.js")).await
    }

    /// Lo que la persona tiene seleccionado en la página, para copiarlo.
    pub async fn selection(&self) -> Result<Value, String> {
        self.evaluated("String(window.getSelection() ?? '').slice(0, 20000)").await
    }
    /// Lo que un bot ve de la página: su texto y lo que en ella se pulsa o se rellena, numerado (see.js).
    pub async fn see(&self) -> Result<Value, String> {
        self.evaluated(include_str!("see.js")).await
    }

    /// Una de las cosas numeradas, lista para lo que se va a hacer con ella (act.js).
    async fn found(&self, n: u64, does: &str, chosen: &str) -> Result<Value, String> {
        let chosen = serde_json::to_string(chosen).unwrap_or_default();
        let found = self.evaluated(&format!("({})({n}, '{does}', {chosen})", include_str!("act.js"))).await?;
        match found["wrong"].as_str() {
            Some(wrong) => Err(wrong.to_owned()),
            None => Ok(found),
        }
    }

    /// Pulsa una de ellas, con el ratón, como lo haría la persona.
    pub async fn click(&self, n: u64) -> Result<(), String> {
        let at = self.found(n, "point", "").await?;
        let (Some(x), Some(y)) = (at["x"].as_f64(), at["y"].as_f64()) else { return Err("No se pudo hallar eso en la página.".into()) };
        self.tap(x, y);
        Ok(())
    }

    /// Pulsa en un punto de lo que se ve, con el ratón.
    pub fn tap(&self, x: f64, y: f64) {
        self.input(&[
            json!({ "t": "move", "x": x, "y": y, "buttons": 0 }),
            json!({ "t": "down", "x": x, "y": y, "button": 0, "buttons": 1, "clicks": 1 }),
            json!({ "t": "up", "x": x, "y": y, "button": 0, "buttons": 0, "clicks": 1 }),
        ]);
    }

    /// Escribe en una de ellas, en el lugar de lo que tuviera. En las de contraseña, no: esas las rellena la persona.
    pub async fn fill(&self, n: u64, text: &str) -> Result<(), String> {
        let secret = self.evaluated(&format!("window[Symbol.for('navegador.cosas')]?.[{}]?.deref()?.type === 'password'", n.saturating_sub(1))).await?;
        if secret == true {
            return Err("Las contraseñas no las escribes tú: pídele a tu usuario que entre él, desde el panel de tu navegador.".into());
        }
        self.found(n, "focus", "").await?;
        if text.is_empty() {
            self.press("Backspace")
        } else {
            self.input(&[json!({ "t": "text", "text": text })]);
            Ok(())
        }
    }

    /// Elige una opción de una lista desplegable, por lo que dice.
    pub async fn choose(&self, n: u64, option: &str) -> Result<(), String> {
        self.found(n, "choose", option).await.map(|_| ())
    }

    /// Pulsa una tecla de las que no escriben.
    pub fn press(&self, key: &str) -> Result<(), String> {
        let (key, code, vk, text) = match key.to_lowercase().as_str() {
            "enter" | "intro" => ("Enter", "Enter", 13, Some("\r")),
            "tab" => ("Tab", "Tab", 9, None),
            "escape" | "esc" => ("Escape", "Escape", 27, None),
            "backspace" | "borrar" => ("Backspace", "Backspace", 8, None),
            "espacio" | "space" => (" ", "Space", 32, Some(" ")),
            "abajo" | "arrowdown" => ("ArrowDown", "ArrowDown", 40, None),
            "arriba" | "arrowup" => ("ArrowUp", "ArrowUp", 38, None),
            "avpag" | "pagedown" => ("PageDown", "PageDown", 34, None),
            "repag" | "pageup" => ("PageUp", "PageUp", 33, None),
            "fin" | "end" => ("End", "End", 35, None),
            "inicio" | "home" => ("Home", "Home", 36, None),
            _ => return Err("Esa tecla no la conozco. Valen: Enter, Tab, Escape, Borrar, Espacio, Arriba, Abajo, AvPag, RePag, Inicio, Fin.".into()),
        };
        let mut down = json!({ "t": "key", "down": true, "key": key, "code": code, "vk": vk });
        if let Some(text) = text {
            down["text"] = json!(text);
        }
        self.input(&[down, json!({ "t": "key", "down": false, "key": key, "code": code, "vk": vk })]);
        Ok(())
    }

    /// Espera a que la página se asiente después de algo que puede haberla llevado a otro sitio.
    pub async fn settle(&self) {
        tokio::time::sleep(Duration::from_millis(600)).await;
        for _ in 0..60 {
            let loading = {
                let state = self.state();
                state.tabs.iter().find(|tab| state.active.as_deref() == Some(&tab.id)).is_some_and(|tab| tab.loading)
            };
            if !loading {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }

    /// Lo que se ve, como imagen (PNG, en base64): para un bot que la quiera mirar.
    pub async fn shot(&self) -> Result<String, String> {
        let session = self.touched().ok_or("El navegador no tiene pestañas.")?;
        let mut shot = self.cdp.send(Some(&session), "Page.captureScreenshot", json!({ "format": "png" })).await?;
        match shot["data"].take() {
            Value::String(image) => Ok(image),
            _ => Err("No se pudo sacar la imagen.".into()),
        }
    }

    /// Un trozo de lo que se ve, como imagen (JPEG, en base64), al doble de su tamaño: la foto de alguien, por ejemplo.
    pub async fn clip(&self, x: f64, y: f64, width: f64, height: f64) -> Result<String, String> {
        let session = self.touched().ok_or("El navegador no tiene pestañas.")?;
        let clip = json!({ "x": x, "y": y, "width": width.min(400.0), "height": height.min(400.0), "scale": 2 });
        let mut shot = self.cdp.send(Some(&session), "Page.captureScreenshot", json!({ "format": "jpeg", "quality": 72, "clip": clip })).await?;
        match shot["data"].take() {
            Value::String(image) => Ok(image),
            _ => Err("No se pudo sacar la imagen.".into()),
        }
    }

    /// Trae una foto de la web, por su dirección, como JPEG (en base64): en una pestaña aparte que se abre para eso y se
    /// cierra después, de modo que pasa por la guarda como cualquier sitio al que se va, y vuelve a la que se veía.
    pub async fn fetched(&self, address: &str) -> Result<String, String> {
        let home = self.state().active.clone();
        let made = self.cdp.send(None, "Target.createTarget", json!({ "url": "about:blank" })).await?;
        let tab = made["targetId"].as_str().ok_or("No se pudo abrir una pestaña para la foto.")?.to_owned();
        let got = self.fetching(&tab, address).await;
        let _ = self.cdp.send(None, "Target.closeTarget", json!({ "targetId": tab })).await;
        for _ in 0..20 {
            if !self.state().tabs.iter().any(|one| one.id == tab) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if let Some(home) = home.filter(|home| self.state().tabs.iter().any(|one| &one.id == home)) {
            self.state().active = Some(home);
            self.recast().await;
        }
        got
    }

    async fn fetching(&self, tab: &str, address: &str) -> Result<String, String> {
        // La pestaña nueva tarda un momento en estar lista, y es la que se ve en cuanto lo está.
        for _ in 0..40 {
            if self.state().active.as_deref() == Some(tab) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if self.state().active.as_deref() != Some(tab) {
            return Err("No se pudo abrir una pestaña para la foto.".into());
        }
        self.goto(address).await?;
        self.settle().await;
        let mut got = self.evaluated(include_str!("canales/foto.js")).await?;
        let wrong = got["wrong"].as_str().map(String::from);
        match (wrong, got["data"].take()) {
            (None, Value::String(image)) => Ok(image),
            (wrong, _) => Err(wrong.unwrap_or_else(|| "Esa foto no se pudo traer.".into())),
        }
    }

    /// Anota que su bot lo está manejando: quien lo mira lo ve.
    pub fn handled(&self) {
        self.state().hand = Some(Instant::now());
    }


    fn kept(&self) -> PathBuf {
        self.folder.join("sesiones.json")
    }

    /// Guarda las sesiones que el navegador olvidaría al cerrarse: las de las cookies sin fecha de caducidad, en que
    /// viven muchos inicios de sesión.
    async fn keep(&self) {
        let Ok(said) = self.cdp.send(None, "Storage.getCookies", json!({})).await else { return };
        let Some(cookies) = said["cookies"].as_array() else { return };
        let kept: Vec<Value> = cookies
            .iter()
            .filter(|cookie| cookie["session"] == true)
            .map(|cookie| {
                let mut cookie = cookie.clone();
                if let Some(fields) = cookie.as_object_mut() {
                    for gone in ["session", "size", "expires"] {
                        fields.remove(gone);
                    }
                }
                cookie
            })
            .collect();
        let aside = self.kept().with_extension("new");
        if std::fs::write(&aside, Value::Array(kept).to_string()).is_ok() {
            let _ = std::fs::rename(&aside, self.kept());
        }
    }

    async fn restore(&self) {
        let Ok(text) = std::fs::read_to_string(self.kept()) else { return };
        let Ok(cookies @ Value::Array(_)) = serde_json::from_str::<Value>(&text) else { return };
        let _ = self.cdp.send(None, "Storage.setCookies", json!({ "cookies": cookies })).await;
    }

    /// Lo cierra, con sus sesiones guardadas.
    pub async fn close(&self) {
        if self.gone.swap(true, Ordering::Relaxed) {
            return;
        }
        self.frames.notify_waiters();
        self.keep().await;
        let _ = tokio::time::timeout(Duration::from_secs(3), self.cdp.send(None, "Browser.close", json!({}))).await;
        let child = self.child.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(mut child) = child {
            if tokio::time::timeout(Duration::from_secs(3), child.wait()).await.is_err() {
                let _ = child.kill().await;
            }
        }
        eprintln!("navegador: cerrado");
    }
}

/// Si eso vale como nombre de un perfil: lo que su página guarda del negocio, y nada que salga de su carpeta.
pub fn is_profile(name: &str) -> bool {
    (8..=40).contains(&name.len()) && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

/// Dónde vive un perfil.
pub fn home(folder: &Path, profile: &str) -> PathBuf {
    folder.join("perfiles").join(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn showing() -> State {
        let tab = Tab { id: "una".into(), session: "sesion".into(), url: "about:blank".into(), title: String::new(), loading: false };
        State { active: Some(tab.id.clone()), cast: Some(tab.id.clone()), tabs: vec![tab], frame: Some((5, "imagen".into())), n: 5, touched: Instant::now(), watched: None, note: None, hand: None, sessions: HashMap::new() }
    }

    #[test]
    fn frame_keeps_the_old_reply_and_only_omits_fields_when_asked() {
        let mut state = showing();
        let mut old = json!({});
        state.add_frame(&mut old, 5, None);
        assert_eq!(old["n"], 5);
        assert_eq!(old["tabs"][0]["id"], "una");
        assert!(old.get("tabsKey").is_none() && old.get("image").is_none());

        let mut first = json!({});
        state.add_frame(&mut first, 0, Some(""));
        assert_eq!(first["image"], "imagen");
        let key = first["tabsKey"].as_str().unwrap();
        assert_eq!(first["tabs"], old["tabs"]);

        let mut quiet = json!({});
        state.add_frame(&mut quiet, 5, Some(key));
        assert_eq!(quiet, json!({ "tabsKey": key }));
        state.tabs[0].loading = true;
        let mut loading = json!({});
        state.add_frame(&mut loading, 5, Some(key));
        assert_eq!(loading["tabs"][0]["loading"], true);
        assert_ne!(loading["tabsKey"], key);
    }

    #[test]
    fn a_frame_is_ready_on_new_image_or_tab_changes() {
        let mut state = showing();
        let key = state.tabs_key();
        assert!(state.frame_ready(None, None));
        assert!(state.frame_ready(Some(4), Some(&key)));
        assert!(!state.frame_ready(Some(5), Some(&key)));
        state.active = Some("otra".into());
        assert!(state.frame_ready(Some(5), Some(&key)));
        // Mientras se cambia la emisión, la imagen anterior ya no cuenta como primera de la nueva pestaña.
        assert!(!state.frame_ready(None, None));
    }
}
