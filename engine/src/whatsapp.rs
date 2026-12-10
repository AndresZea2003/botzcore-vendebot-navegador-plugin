//! WhatsApp Web en uno de estos navegadores: lo que el plugin WhatsApp le pide al programa (es este mismo, arrancado
//! aparte para él). Leer y escribir es mirar y manejar su página como lo haría su persona: se lee lo que la página
//! enseña (canales/whatsapp/*.js) y se pulsa y se teclea de verdad, que a lo que no es de verdad no le hace caso.
//!
//! Va por lo que su página lleva puesto para sus propias pruebas (`data-testid`), que es lo que menos le cambia. Si
//! cambia, esto deja de hallar las cosas y lo dice; no hace nada a ciegas.
//!
//! Abrir un chat lo da por leído ante quien escribió: es lo que hace WhatsApp Web al abrirlo, y no hay otra forma de
//! leerlo por aquí.

use std::time::Duration;

use serde_json::{Value, json};

use crate::browser::Browser;

const HOME: &str = "https://web.whatsapp.com/";
const CHAT: &str = include_str!("canales/whatsapp/chat.js");
const ROW: &str = include_str!("canales/whatsapp/fila.js");

fn called(source: &str, with: &Value) -> String {
    format!("({source})({with})")
}

/// Lo que dice un texto, sin lo que la caja de WhatsApp pinta a su manera mientras se escribe: los emojis (que pone
/// como imágenes), las marcas de formato (los asteriscos de la negrita, los guiones de una lista, que vuelve
/// viñetas), los espacios y los saltos de línea. Quedan sus letras y sus cifras, que es por lo que se compara.
fn bare(text: &str) -> String {
    text.chars().filter(|letter| letter.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Pone un texto, entero y de una vez, en una caja de escribir de WhatsApp Web, como quien lo pega (escribir.js):
/// tecleado, la caja lo arregla a su manera mientras se escribe (vuelve lista lo que empieza por un guion, y a la línea
/// siguiente le pone otro), y lo que queda no es lo que se quería.
async fn write(browser: &Browser, field: &str, text: &str) -> Result<(), String> {
    let put = browser.evaluated(&format!("({})({}, {})", include_str!("canales/whatsapp/escribir.js"), json!(field), json!(text))).await?;
    match put["wrong"].as_str() {
        Some(wrong) => Err(wrong.to_owned()),
        None => Ok(()),
    }
}

/// Cómo está su cuenta: `loading`, `qr` (sin vincular, enseña su código) o `ready`. Lo abre, si no lo está.
pub async fn state(browser: &Browser) -> Result<Value, String> {
    let there = browser.said()["tabs"].as_array().and_then(|tabs| tabs.iter().find(|tab| tab["active"] == true)).and_then(|tab| tab["url"].as_str()).is_some_and(|url| url.starts_with(HOME));
    if !there {
        browser.goto(HOME).await?;
        return Ok(json!("loading"));
    }
    Ok(browser.evaluated(include_str!("canales/whatsapp/estado.js")).await.unwrap_or_else(|_| json!("loading")))
}

/// Los chats que se ven en su lista, con cuántos mensajes tiene cada uno sin leer.
pub async fn chats(browser: &Browser) -> Result<Value, String> {
    browser.evaluated(include_str!("canales/whatsapp/lista.js")).await
}

/// Abre el chat que se llama así, si no es ya el que está abierto.
async fn open(browser: &Browser, name: &str) -> Result<(), String> {
    let is = |chat: &Value| chat["name"].as_str() == Some(name);
    if is(&browser.evaluated(&called(CHAT, &json!(1))).await?) {
        return Ok(());
    }
    // Dos veces: la primera lo trae a la vista, y la segunda dice dónde quedó.
    browser.evaluated(&called(ROW, &json!(name))).await?;
    tokio::time::sleep(Duration::from_millis(250)).await;
    let at = browser.evaluated(&called(ROW, &json!(name))).await?;
    let (Some(x), Some(y)) = (at["x"].as_f64(), at["y"].as_f64()) else { return Err("Ese chat no está a la vista en la lista de WhatsApp.".into()) };
    browser.tap(x, y);
    for _ in 0..25 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if is(&browser.evaluated(&called(CHAT, &json!(1))).await?) {
            // Sus mensajes llegan un momento después que su nombre.
            tokio::time::sleep(Duration::from_millis(500)).await;
            return Ok(());
        }
    }
    Err("No se pudo abrir ese chat en WhatsApp.".into())
}

/// Un chat, abierto para eso: si es un grupo, y sus últimos mensajes.
pub async fn read(browser: &Browser, name: &str, most: u64) -> Result<Value, String> {
    open(browser, name).await?;
    // Sus mensajes se pintan poco a poco al abrirlo: se espera a que dejen de llegar.
    let mut chat = Value::Null;
    let mut before = usize::MAX;
    let mut steady = 0;
    for _ in 0..16 {
        chat = browser.evaluated(&called(CHAT, &json!(most.clamp(1, 60)))).await?;
        let now = chat["messages"].as_array().map_or(0, Vec::len);
        // Quieto unas cuantas veces seguidas: el primero llega solo, y los demás un momento después.
        steady = if now > 0 && now == before { steady + 1 } else { 0 };
        if steady >= 3 || now as u64 >= most.clamp(1, 60) {
            break;
        }
        before = now;
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    // Su foto, si tiene una: sacada de lo que se ve (en su fila de la lista, o en la cabecera del chat), como imagen
    // que cabe en cualquier sitio.
    let row = browser.evaluated(&called(ROW, &json!(name))).await.unwrap_or_default();
    let face = if row["face"].is_object() { &row["face"] } else { &chat["face"] };
    let photo = match (face["x"].as_f64(), face["y"].as_f64(), face["width"].as_f64(), face["height"].as_f64()) {
        (Some(x), Some(y), Some(width), Some(height)) => browser.clip(x, y, width, height).await.ok().map(|image| format!("data:image/jpeg;base64,{image}")),
        _ => None,
    };
    if let Some(chat) = chat.as_object_mut() {
        chat.remove("box");
        chat.remove("face");
        if let Some(photo) = photo {
            chat.insert("photo".into(), json!(photo));
        }
    }
    Ok(chat)
}

/// Escribe algo en un chat y lo manda. `dry`: lo escribe, mira que quedó escrito y lo borra sin mandarlo.
pub async fn send(browser: &Browser, name: &str, text: &str, dry: bool) -> Result<Value, String> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 4000 {
        return Err("Eso no se puede mandar: o no dice nada, o es demasiado largo.".into());
    }
    open(browser, name).await?;
    let chat = browser.evaluated(&called(CHAT, &json!(3))).await?;
    let (Some(x), Some(y)) = (chat["box"]["x"].as_f64(), chat["box"]["y"].as_f64()) else { return Err("En ese chat no se puede escribir.".into()) };
    // Lo que su persona dejó a medio escribir ahí es suyo: no se le escribe encima ni se le manda.
    if !chat["box"]["text"].as_str().unwrap_or_default().trim().is_empty() {
        return Err("En ese chat hay algo a medio escribir, y no se toca: mándalo o bórralo tú.".into());
    }
    browser.tap(x, y);
    tokio::time::sleep(Duration::from_millis(250)).await;
    let key = |key: &str, code: &str, vk: u32, mods: u32, down: bool| json!({ "t": "key", "down": down, "key": key, "code": code, "vk": vk, "mods": mods });
    write(browser, r#"#main [data-testid="conversation-compose-box-input"]"#, text).await?;
    tokio::time::sleep(Duration::from_millis(350)).await;
    let written = browser.evaluated(&called(CHAT, &json!(1))).await?;
    let clear = || browser.input(&[key("a", "KeyA", 65, 2, true), key("a", "KeyA", 65, 2, false), key("Backspace", "Backspace", 8, 0, true), key("Backspace", "Backspace", 8, 0, false)]);
    if bare(written["box"]["text"].as_str().unwrap_or_default()) != bare(text) {
        clear();
        return Err("No quedó escrito como debía, y no se mandó.".into());
    }
    if dry {
        clear();
        tokio::time::sleep(Duration::from_millis(300)).await;
        let after = browser.evaluated(&called(CHAT, &json!(1))).await?;
        return Ok(json!({ "typed": true, "text": written["box"]["text"], "cleared": after["box"]["text"].as_str().unwrap_or_default().trim().is_empty() }));
    }
    // Salió si la caja quedó vacía y lo último del chat es un mensaje propio que antes no estaba. No se compara lo que
    // dice: WhatsApp lo pinta a su manera (la negrita sin sus asteriscos, los emojis como imágenes), y no coincidiría.
    let before = written["messages"].as_array().and_then(|all| all.last()).map(|one| one["id"].clone());
    browser.press("Enter")?;
    for _ in 0..24 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        let now = browser.evaluated(&called(CHAT, &json!(1))).await?;
        let last = now["messages"].as_array().and_then(|all| all.last());
        if let Some(last) = last.filter(|last| last["out"] == true && Some(&last["id"]) != before.as_ref())
            && now["box"]["text"].as_str().unwrap_or_default().trim().is_empty()
        {
            return Ok(json!({ "sent": last["id"] }));
        }
    }
    Err("No se pudo comprobar que el mensaje saliera: míralo en WhatsApp.".into())
}

/// Manda una foto de la web a un chat, por su dirección, con un pie si se da. La trae el propio navegador, en otra
/// pestaña (pasa por la guarda como cualquier sitio).
pub async fn show(browser: &Browser, name: &str, address: &str, caption: &str, dry: bool) -> Result<Value, String> {
    if !address.starts_with("https://") {
        return Err("Una foto se manda por su dirección en la web, con https.".into());
    }
    let image = browser.fetched(address).await?;
    shown(browser, name, &image, caption, dry).await
}

/// Manda una foto (JPEG, en base64) a un chat, con un pie si se da: se le pega a WhatsApp Web en la caja de escribir,
/// que enseña cómo va a quedar antes de mandarla. `dry`: llega hasta ahí y la descarta, sin mandarla.
pub async fn shown(browser: &Browser, name: &str, image: &str, caption: &str, dry: bool) -> Result<Value, String> {
    open(browser, name).await?;
    let chat = browser.evaluated(&called(CHAT, &json!(1))).await?;
    if chat["box"].is_null() {
        return Err("En ese chat no se puede escribir.".into());
    }
    // Lo que su persona dejó a medio escribir ahí es suyo: no se le pega nada encima.
    if !chat["box"]["text"].as_str().unwrap_or_default().trim().is_empty() {
        return Err("En ese chat hay algo a medio escribir, y no se toca: mándalo o bórralo tú.".into());
    }
    let before = chat["messages"].as_array().and_then(|all| all.last()).map(|one| one["id"].clone());
    let pasted = browser.evaluated(&called(include_str!("canales/whatsapp/pegar.js"), &json!(image))).await?;
    if let Some(wrong) = pasted["wrong"].as_str() {
        return Err(wrong.to_owned());
    }
    const VIEW: &str = include_str!("canales/whatsapp/vista.js");
    let mut view = Value::Null;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        view = browser.evaluated(VIEW).await?;
        if view["caption"].is_object() {
            break;
        }
    }
    // La descarta, si quedó a medias: con Escape, y diciendo que sí donde pregunte.
    let discard = async || {
        let _ = browser.press("Escape");
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            let Ok(now) = browser.evaluated(VIEW).await else { continue };
            if now["open"] != true {
                return true;
            }
            if let (Some(x), Some(y)) = (now["discard"]["x"].as_f64(), now["discard"]["y"].as_f64()) {
                browser.tap(x, y);
            }
        }
        false
    };
    let (Some(x), Some(y)) = (view["caption"]["x"].as_f64(), view["caption"]["y"].as_f64()) else {
        discard().await;
        return Err("WhatsApp no enseñó la foto para mandarla.".into());
    };
    if dry {
        return Ok(json!({ "shown": true, "discarded": discard().await }));
    }
    // El pie, y mandarla: Intro en la caja del pie la manda.
    browser.tap(x, y);
    tokio::time::sleep(Duration::from_millis(250)).await;
    if !caption.trim().is_empty() {
        write(browser, r#"[data-testid="media-caption-input-container"]"#, caption.trim()).await?;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    browser.press("Enter")?;
    // Salió si la vista se cerró y lo último del chat es un mensaje propio que antes no estaba.
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let now = browser.evaluated(&called(CHAT, &json!(1))).await?;
        let gone = browser.evaluated(VIEW).await.is_ok_and(|view| view["open"] != true);
        let last = now["messages"].as_array().and_then(|all| all.last());
        if let Some(last) = last.filter(|last| gone && last["out"] == true && Some(&last["id"]) != before.as_ref()) {
            return Ok(json!({ "sent": last["id"] }));
        }
    }
    discard().await;
    Err("No se pudo comprobar que la foto saliera: míralo en WhatsApp.".into())
}
