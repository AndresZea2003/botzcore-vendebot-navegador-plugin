//! El programa del plugin Navegador, que el motor de botzcore arranca en la máquina (engine/src/plugins). Su página
//! en Vendebot le dice qué hacer, por el motor: una línea de JSON por cosa (`{id, said}`), contestada con otra del
//! mismo número. Nada más entra ni sale de él.
//!
//!   look                          qué navegador hay en esta máquina
//!   open {profile, url?}          abre el navegador de ese perfil, o lo da si ya lo está
//!   frame {profile, seen}         cómo está, y la imagen de lo que se ve si hay una posterior a `seen`
//!   input {profile, events}       ratón, rueda, teclas y texto, sobre lo que se ve
//!   go {profile, url}             va a una dirección, o la busca
//!   nav {profile, action}         back, forward, reload, stop
//!   tab {profile, action, tab}    new, select, close
//!   read {profile}                lo que la página dice de sí misma (read.js)
//!   harvest {profile}             lo que vende la tienda que se ve, y quién es (harvest.js)
//!   selection {profile}           el texto seleccionado
//!   close {profile}               lo cierra
//!   sound {profile, on}           que se oiga o no lo que suena en él, por los altavoces de esta máquina
//!   wa.state {profile}            abre WhatsApp Web en él y dice cómo está su cuenta (whatsapp.rs, para el plugin WhatsApp)
//!   wa.chats {profile}            los chats que se ven en su lista, con cuántos mensajes sin leer
//!   wa.read {profile, chat, most} abre ese chat y da sus últimos mensajes
//!   wa.send {profile, chat, text} escribe eso en ese chat y lo manda (`dry`: lo escribe y lo borra, sin mandarlo);
//!                                 con `image`, manda esa foto de la web, con el texto de pie
//!   ms.state / ig.state / mp.state {profile} abre la bandeja al arrancar y da `loading`, `login`, `ready` o `away`
//!   ms.chats / ig.chats / mp.chats {profile} los chats que se ven en la lista, con sus mensajes sin leer
//!   ms.read / ig.read / mp.read {profile, chat, most?} abre ese chat y da sus últimos mensajes
//!   ms.send / ig.send / mp.send {profile, chat, text?, image?, photo?, dry?} prueba el envío y borra lo preparado;
//!                                 el plugin pide la aprobación o comprueba el permiso automático antes de pasar `dry: false`
//!   mp.publish {profile, listing: {title, price, description, category?, condition?, photos}, dry?}
//!                                 rellena el formulario y devuelve `published` y `filled`; solo pulsa Publicar con `dry: false`
//!   hold {profile, on}            su persona toma el control, o se lo devuelve a su bot
//!   hands.seen {profiles, since}  cuáles de esos se puso a usar su bot desde entonces
//!   hands {profile, on}           deja, o deja de dejar, que su bot lo maneje (hands.rs)
//!
//! Lo que no se pudo se contesta como `{wrong: "…"}`, en palabras para la persona.

mod browser;
mod canal;
mod cdp;
mod fotos;
mod guard;
mod hands;
mod whatsapp;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, mpsc};

use browser::Browser;
use guard::Guard;

/// Cuántos navegadores abiertos a la vez en una máquina: el de cada negocio y el de cada bot que se esté usando. Al
/// llegar al tope se cierra el que más lleva sin usarse, si nadie lo mira: sus sesiones quedan.
const MOST: usize = 4;

struct App {
    folder: PathBuf,
    guard: Arc<Guard>,
    open: Mutex<HashMap<String, Arc<Browser>>>,
    /// Los perfiles cuyo navegador puede manejar su bot, porque su persona lo dejó (hands.rs).
    allowed: std::sync::Mutex<HashSet<String>>,
    /// En cuáles se oye lo que suena, y en cuáles no, dicho por quien los mira (`sonido.json`): callado, el que nadie dijo.
    sounds: std::sync::Mutex<HashMap<String, bool>>,
    /// Qué bots se pusieron a usar el suyo, para que Vendebot se lo enseñe a su persona (`hands.seen`).
    acts: std::sync::Mutex<Acts>,
    /// Lo que se hace en la página de un canal, de una cosa en una.
    channel: Mutex<()>,
}

/// Cada vez que un bot se pone a usar su navegador, o pide que se enseñe, un número más: por perfil, el último.
#[derive(Default)]
struct Acts {
    seq: u64,
    by: HashMap<String, (u64, std::time::Instant)>,
}

impl App {
    /// El navegador de un perfil, si está abierto.
    async fn there(&self, profile: &str) -> Option<Arc<Browser>> {
        let mut open = self.open.lock().await;
        open.retain(|_, browser| !browser.gone());
        open.get(profile).cloned()
    }

    /// El navegador de un perfil: el que ya está abierto, o uno que se abre ahora.
    async fn opened(&self, profile: &str) -> Result<Arc<Browser>, String> {
        // Tomado mientras se abre: dos que lo piden a la vez tienen el mismo.
        let mut open = self.open.lock().await;
        open.retain(|_, browser| !browser.gone());
        if let Some(browser) = open.get(profile) {
            return Ok(browser.clone());
        }
        if open.len() >= MOST {
            let idle = open.iter().filter_map(|(name, browser)| Some((browser.unused()?, name.clone()))).max();
            if let Some((_, name)) = idle
                && let Some(browser) = open.remove(&name)
            {
                browser.close().await;
            }
        }
        if open.len() >= MOST {
            return Err("Hay demasiados navegadores abiertos en esta máquina. Se cierran solos al rato de no usarse.".into());
        }
        // Suena el que su persona dijo que suene; el que no dijo nada, si en esta máquina hay quien lo mire desde ella (`*`).
        let sound = {
            let sounds = self.sounds.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            sounds.get(profile).or_else(|| sounds.get("*")).copied().unwrap_or(false)
        };
        let browser = Browser::launch(browser::home(&self.folder, profile), self.guard.clone(), sound).await?;
        open.insert(profile.to_owned(), browser.clone());
        Ok(browser)
    }

    async fn does(&self, said: &Value) -> Result<Value, String> {
        let does = said["does"].as_str().unwrap_or_default();
        if does == "look" {
            // `hands`: la orden con que un bot maneja el suyo, que es este mismo ejecutable.
            let hands = std::env::current_exe().ok().map(|exe| exe.display().to_string().replace(std::path::MAIN_SEPARATOR, "/"));
            return Ok(json!({ "speaks": 2, "browser": browser::found().map(|found| found.name), "hands": hands }));
        }
        // De los perfiles que se dicen (los de los bots de un negocio, que solo su página sabe), cuáles se pusieron a
        // usar el suyo desde la última vez que se preguntó: Vendebot se lo enseña entonces a su persona.
        if does == "hands.seen" {
            let profiles: Vec<&str> = said["profiles"].as_array().map(|all| all.iter().filter_map(Value::as_str).filter(|name| browser::is_profile(name)).take(200).collect()).unwrap_or_default();
            let acts = self.acts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let show: Vec<&str> = match said["since"].as_u64() {
                Some(since) => profiles.iter().copied().filter(|profile| acts.by.get(*profile).is_some_and(|(shown, _)| *shown > since)).collect(),
                None => Vec::new(),
            };
            return Ok(json!({ "seq": acts.seq, "show": show, "allowed": profiles.iter().any(|profile| self.lets(profile)) }));
        }
        let profile = said["profile"].as_str().filter(|name| browser::is_profile(name)).ok_or("Falta de qué negocio es el navegador.")?;
        // Si su bot puede manejarlo: lo decide su persona, y queda guardado.
        if does == "hands" {
            let mut allowed = self.allowed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let changed = if said["on"] == true { allowed.insert(profile.to_owned()) } else { allowed.remove(profile) };
            if changed {
                hands::keep(&self.folder, &allowed);
            }
            return Ok(json!({ "allowed": allowed.contains(profile) }));
        }
        if does == "open" {
            // Quien lo mira desde la misma máquina lo oye, mientras no haya dicho otra cosa: dicho una vez, queda.
            if let Some(here) = said["here"].as_bool() {
                let mut sounds = self.sounds.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                // Y vale para los demás navegadores de esta máquina a los que nadie dijo nada: el de un bot que se
                // pone a usarlo antes de que lo miren ya puede sonar.
                if !sounds.contains_key(profile) || (here && !sounds.contains_key("*")) {
                    sounds.entry(profile.to_owned()).or_insert(here);
                    if here {
                        sounds.entry("*".to_owned()).or_insert(true);
                    }
                    hands::keep_sounds(&self.folder, &sounds);
                }
            }
            let browser = self.opened(profile).await?;
            if let Some(url) = said["url"].as_str() {
                browser.goto(url).await?;
            }
            let mut said = browser.said();
            said["allowed"] = json!(self.lets(profile));
            return Ok(said);
        }
        // Que se oiga o no. A uno que puede sonar se le calla o se le deja sonar sin cerrarlo (`hush`); uno arrancado
        // callado solo suena abriéndolo de nuevo, y entonces vuelve a la página en que estaba.
        if does == "sound" {
            let on = said["on"] == true;
            {
                let mut sounds = self.sounds.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                sounds.insert(profile.to_owned(), on);
                hands::keep_sounds(&self.folder, &sounds);
            }
            let was = self.there(profile).await;
            if let Some(browser) = was.as_ref().filter(|browser| browser.audible) {
                browser.hush(!on).await;
                let mut said = browser.said();
                said["allowed"] = json!(self.lets(profile));
                return Ok(said);
            }
            let at = match &was {
                Some(browser) if on => {
                    let at = browser.said()["tabs"].as_array().and_then(|tabs| tabs.iter().find(|tab| tab["active"] == true)).and_then(|tab| tab["url"].as_str().map(String::from));
                    self.open.lock().await.remove(profile);
                    browser.close().await;
                    at
                }
                _ => None,
            };
            let browser = self.opened(profile).await?;
            if let Some(at) = at.filter(|at| at.starts_with("http")) {
                browser.goto(&at).await?;
            }
            let mut said = browser.said();
            said["allowed"] = json!(self.lets(profile));
            return Ok(said);
        }
        // WhatsApp Web (el plugin WhatsApp arranca este mismo programa): lo abre si no lo está, y dice cómo está su cuenta.
        if let Some(asked) = does.strip_prefix("wa.") {
            let browser = self.opened(profile).await?;
            let chat = said["chat"].as_str().unwrap_or_default();
            // De una en una: dos cosas a la vez en la misma página se pisarían (abrir un chat mientras se escribe en otro).
            let _one = self.channel.lock().await;
            return Ok(match asked {
                "state" => json!({ "state": whatsapp::state(&browser).await? }),
                "chats" => json!({ "chats": whatsapp::chats(&browser).await? }),
                "read" => json!({ "chat": whatsapp::read(&browser, chat, said["most"].as_u64().unwrap_or(12)).await? }),
                // Una foto, por su dirección en la web (con su pie, si lo lleva), o un mensaje.
                // O la foto de un producto que está en este equipo, por el nombre del producto (fotos.rs).
                "send" => match (said["photo"].as_str(), said["image"].as_str()) {
                    (Some(photo), _) => {
                        let image = fotos::found(&self.folder, profile, photo)?;
                        whatsapp::shown(&browser, chat, &image, said["text"].as_str().unwrap_or_default(), said["dry"] == true).await?
                    }
                    (None, Some(image)) => whatsapp::show(&browser, chat, image, said["text"].as_str().unwrap_or_default(), said["dry"] == true).await?,
                    (None, None) => whatsapp::send(&browser, chat, said["text"].as_str().unwrap_or_default(), said["dry"] == true).await?,
                },
                _ => return Err("Eso no se le pide a WhatsApp.".into()),
            });
        }
        if let Some((prefix, action)) = does.split_once('.')
            && let Some(canal) = canal::Canal::named(prefix)
        {
            let order = canal.order(action, said)?;
            let _one = self.channel.lock().await;
            let browser = self.opened(profile).await?;
            return canal.run(&browser, &self.folder, profile, order).await;
        }
        // Cerrado: quien lo mira lo sabe, y lo vuelve a abrir si quiere.
        let Some(browser) = self.there(profile).await else { return Ok(json!({ "closed": true })) };
        match does {
            "hold" => browser.hold(said["on"] == true),
            "frame" => {
                let mut said = browser.frame(said["seen"].as_u64().unwrap_or(0)).await;
                said["allowed"] = json!(self.lets(profile));
                return Ok(said);
            }
            "input" => browser.input(said["events"].as_array().map_or(&[], Vec::as_slice)),
            "go" => browser.goto(said["url"].as_str().unwrap_or_default()).await?,
            "nav" => browser.nav(said["action"].as_str().unwrap_or_default()).await?,
            "tab" => browser.tab(said["action"].as_str().unwrap_or_default(), said["tab"].as_str().unwrap_or_default()).await?,
            "read" => return Ok(json!({ "page": browser.read().await? })),
            "harvest" => return Ok(json!({ "found": browser.harvest().await? })),
            "selection" => return Ok(json!({ "text": browser.selection().await? })),
            "close" => {
                browser.close().await;
                return Ok(json!({ "closed": true }));
            }
            _ => return Err("Eso no se le pide al navegador.".into()),
        }
        Ok(browser.said())
    }

    /// Anota que un bot hace algo en el suyo. Cuenta como ponerse a usarlo si llevaba un rato sin hacerlo, o si lo pide.
    fn acted(&self, profile: &str, show: bool) {
        let mut acts = self.acts.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let now = std::time::Instant::now();
        let began = show || acts.by.get(profile).is_none_or(|(_, at)| at.elapsed() > std::time::Duration::from_secs(60));
        let shown = if began {
            acts.seq += 1;
            acts.seq
        } else {
            acts.by.get(profile).map_or(0, |(shown, _)| *shown)
        };
        acts.by.insert(profile.to_owned(), (shown, now));
    }

    /// Si su persona le dejó a su bot el navegador de ese perfil.
    fn lets(&self, profile: &str) -> bool {
        self.allowed.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(profile)
    }

    /// Lo que un bot pide de su navegador, con su orden (hands.rs): lo hace, y dice en palabras lo que se ve después.
    /// Con una imagen, donde la pidió.
    pub async fn hand(&self, profile: &str, words: &[String]) -> Result<(String, Option<String>), String> {
        if !browser::is_profile(profile) {
            return Err("Ese no es tu navegador. Usa la orden tal como está en tus reglas.".into());
        }
        if !self.lets(profile) {
            return Err("Tu usuario no te ha dejado manejar tu navegador. Puede hacerlo en Vendebot, en el panel de tu navegador.".into());
        }
        let verb = words.first().map(|verb| verb.to_lowercase()).unwrap_or_default();
        let rest = words.get(1..).unwrap_or_default().join(" ");
        let number = || words.get(1).and_then(|n| n.trim_matches(['[', ']']).parse::<u64>().ok()).filter(|n| *n > 0).ok_or("Falta el número de lo que quieres usar: los ves con «ver».");
        let after = || words.get(2..).unwrap_or_default().join(" ");
        let browser = self.opened(profile).await?;
        // Mientras su persona tiene el control, el bot mira y no toca: lo demás espera a que se lo devuelvan.
        if browser.held() && !matches!(verb.as_str(), "ver" | "leer" | "captura" | "mostrar" | "enseñar") {
            return Err("Tu usuario tiene ahora el control de tu navegador, y mientras lo tiene no puedes hacer nada en él (sí mirarlo, con «ver»). Díselo, y espera a que te lo devuelva: lo hace con «Devolver el control», bajo tu navegador.".into());
        }
        browser.handled();
        self.acted(profile, verb == "mostrar");
        match verb.as_str() {
            "mostrar" | "enseñar" => return Ok(("Hecho: Vendebot le abre a tu usuario el panel con tu navegador, si te tiene a la vista.".into(), None)),
            "abrir" | "ir" | "buscar" => {
                if rest.trim().is_empty() {
                    return Err("Falta la dirección, o lo que buscar.".into());
                }
                browser.goto(&rest).await?;
                browser.settle().await;
            }
            "ver" | "leer" => {}
            "clic" | "click" | "pulsar" => {
                browser.click(number()?).await?;
                browser.settle().await;
            }
            "escribir" => {
                browser.fill(number()?, &after()).await?;
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            }
            "elegir" => {
                browser.choose(number()?, &after()).await?;
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            }
            "tecla" => {
                browser.press(rest.trim())?;
                browser.settle().await;
            }
            "atras" | "atrás" => {
                browser.nav("back").await?;
                browser.settle().await;
            }
            "adelante" => {
                browser.nav("forward").await?;
                browser.settle().await;
            }
            "recargar" => {
                browser.nav("reload").await?;
                browser.settle().await;
            }
            // Solo al trabajar en el programa (con NAVEGADOR_PRUEBAS puesto al arrancarlo): corre algo en la página y da lo que dé.
            "foto" if std::env::var_os("NAVEGADOR_PRUEBAS").is_some() => {
                let image = browser.fetched(rest.trim()).await?;
                let at = self.folder.join("prueba-foto.jpg");
                std::fs::write(&at, hands::bytes(&image)).map_err(|wrong| wrong.to_string())?;
                return Ok((format!("{} · {} bytes", at.display(), hands::bytes(&image).len()), None));
            }
            "punto" if std::env::var_os("NAVEGADOR_PRUEBAS").is_some() => {
                let at: Vec<f64> = rest.split_whitespace().filter_map(|one| one.parse().ok()).collect();
                if let [x, y] = at[..] {
                    browser.tap(x, y);
                }
                return Ok(("pulsado".into(), None));
            }
            "js" if std::env::var_os("NAVEGADOR_PRUEBAS").is_some() => return Ok((browser.evaluated(&rest).await?.to_string(), None)),
            "captura" => return Ok((String::new(), Some(browser.shot().await?))),
            _ => return Err(format!("Esa orden no la tiene tu navegador.\n\n{}", hands::HELP)),
        }
        browser.handled();
        let view = browser.see().await?;
        let note = browser.said()["note"].as_str().map(String::from);
        Ok((hands::shown(&view, note.as_deref()), None))
    }

    async fn answered(&self, said: &Value) -> Value {
        self.does(said).await.unwrap_or_else(|wrong| json!({ "wrong": wrong }))
    }

    async fn shut(&self) {
        let open: Vec<_> = self.open.lock().await.drain().map(|(_, browser)| browser).collect();
        for browser in open {
            browser.close().await;
        }
    }
}

/// Ata a este programa todo lo que arranque: si muere de golpe, sus navegadores mueren con él, y no quedan sueltos.
#[cfg(windows)]
fn bound() {
    use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: llamadas del sistema con lo que piden: un trabajo sin nombre, y sus límites en una estructura de su tamaño.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return;
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(job, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32);
        // El trabajo se deja abierto a propósito: se cierra con este programa, y con él lo que haya dentro.
        AssignProcessToJobObject(job, GetCurrentProcess());
    }
}

#[cfg(not(windows))]
fn bound() {}

#[derive(Deserialize)]
struct Told {
    id: u64,
    #[serde(default)]
    said: Value,
}

/// El programa entero: lo que hace el binario de este plugin, y el del plugin WhatsApp, que es este mismo.
pub fn main() {
    // Con algo que decirle, es la orden de un bot (hands.rs); sin nada, el programa que el motor arranca.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        std::process::exit(hands::order(&args));
    }
    let Ok(runtime) = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() else { return };
    runtime.block_on(run());
}

async fn run() {
    bound();
    let folder = std::env::var_os("BOTZCORE_PLUGIN_FOLDER").map_or_else(|| PathBuf::from("."), PathBuf::from);
    let allowed = std::sync::Mutex::new(hands::allowed(&folder));
    let sounds = std::sync::Mutex::new(hands::sounds(&folder));
    let app = Arc::new(App { folder, guard: Arc::default(), open: Mutex::default(), allowed, sounds, acts: Default::default(), channel: Mutex::default() });
    tokio::spawn(hands::serve(app.clone()));
    let (out, mut written) = mpsc::unbounded_channel::<String>();
    let writing = tokio::spawn(async move {
        let mut stdout = tokio::io::stdout();
        while let Some(mut line) = written.recv().await {
            line.push('\n');
            if stdout.write_all(line.as_bytes()).await.is_err() || stdout.flush().await.is_err() {
                break;
            }
        }
    });
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(Told { id, said }) = serde_json::from_str::<Told>(&line) else { continue };
        let answer = move |answered: Value| json!({ "id": id, "said": answered }).to_string();
        // Lo que la persona hace con el ratón y las teclas, en el orden en que llega; lo demás, cada cosa a su paso.
        if said["does"] == "input" {
            let _ = out.send(answer(app.answered(&said).await));
            continue;
        }
        let (app, out) = (app.clone(), out.clone());
        tokio::spawn(async move {
            let _ = out.send(answer(app.answered(&said).await));
        });
    }
    // El motor soltó la línea: se acabó.
    app.shut().await;
    drop(out);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), writing).await;
}
