//! Los canales que usan una bandeja web. El contrato y las esperas van aquí; lo que cada página enseña se busca
//! con su adaptador, porque son páginas ajenas y cambian por su cuenta.

use std::path::Path;
use std::time::Duration;

use serde_json::{Value, json};
use url::Url;

use crate::{browser::Browser, fotos};

const DOM: &str = include_str!("canales/dom.js");
const CHAT: &str = include_str!("canales/chat.js");
const PUBLICAR: &str = include_str!("canales/marketplace/publicar.js");
const CREATE: &str = "https://www.facebook.com/marketplace/create/item";
const PAUSE: Duration = Duration::from_millis(250);

pub struct Canal {
    home: &'static str,
    adapter: &'static str,
    marketplace: bool,
}

pub enum Order<'a> {
    State,
    Chats,
    Read { name: &'a str, most: u64 },
    Send { name: &'a str, text: &'a str, photo: Option<Photo<'a>>, dry: bool },
    Publish { listing: Value, dry: bool },
}

pub enum Photo<'a> {
    Local(&'a str),
    Web(Url),
}

impl Canal {
    pub fn named(prefix: &str) -> Option<Self> {
        let (home, adapter) = match prefix {
            // Messenger dentro de Facebook, que es donde la persona tiene su sesión: la misma que usa Marketplace.
            "ms" => ("https://www.facebook.com/messages/", include_str!("canales/messenger/adaptador.js")),
            "ig" => ("https://www.instagram.com/direct/inbox/", include_str!("canales/instagram/adaptador.js")),
            "mp" => ("https://www.facebook.com/marketplace/inbox/", include_str!("canales/marketplace/adaptador.js")),
            _ => return None,
        };
        Some(Self { home, adapter, marketplace: prefix == "mp" })
    }

    pub fn order<'a>(&self, action: &str, said: &'a Value) -> Result<Order<'a>, String> {
        let chat = || said["chat"].as_str().map(str::trim).filter(|name| !name.is_empty()).ok_or_else(|| "Falta el nombre del chat.".to_owned());
        let dry = said["dry"].as_bool() != Some(false);
        Ok(match action {
            "state" => Order::State,
            "chats" => Order::Chats,
            "read" => Order::Read { name: chat()?, most: said["most"].as_u64().unwrap_or(12).clamp(1, 60) },
            "send" => {
                let name = chat()?;
                let text = match said.get("text").filter(|text| !text.is_null()) {
                    Some(text) => text.as_str().ok_or("El mensaje debe ser texto.")?.trim(),
                    None => "",
                };
                let photo = match (said.get("photo").filter(|value| !value.is_null()), said.get("image").filter(|value| !value.is_null())) {
                    (Some(photo), _) => Some(Photo::Local(photo.as_str().ok_or("Falta el nombre de la foto del producto.")?)),
                    (None, Some(image)) => Some(Photo::Web(photo_url(image)?)),
                    (None, None) => None,
                };
                if (text.is_empty() && photo.is_none()) || text.chars().count() > 4000 {
                    return Err("Eso no se puede mandar: o no dice nada, o es demasiado largo.".into());
                }
                Order::Send { name, text, photo, dry }
            }
            "publish" if self.marketplace => Order::Publish { listing: listing(&said["listing"])?, dry },
            _ => return Err("Esa orden no está disponible en este canal.".into()),
        })
    }

    async fn eval(&self, browser: &Browser, script: &str, action: &str, args: &Value) -> Result<Value, String> {
        let origin = Url::parse(self.home).expect("dirección del canal").origin().ascii_serialization();
        let expression = format!("({script})(({DOM}), ({}), {}, {}, {args})", self.adapter, json!(origin), json!(action));
        let result = match args["tab"].as_str() {
            Some(tab) => browser.evaluated_in(tab, &expression).await?,
            None => browser.evaluated(&expression).await?,
        };
        match result["wrong"].as_str() {
            Some(wrong) => Err(wrong.to_owned()),
            None => Ok(result),
        }
    }

    pub async fn run(&self, browser: &Browser, folder: &Path, profile: &str, order: Order<'_>) -> Result<Value, String> {
        match order {
            Order::State => Ok(json!({ "state": self.state(browser).await? })),
            Order::Chats => Ok(json!({ "chats": self.settled(browser, "chats", &Value::Null).await? })),
            Order::Read { name, most } => {
                let args = self.open(browser, name, most).await?;
                let mut chat = self.view(browser, &args).await?;
                if let (Some(x), Some(y), Some(width), Some(height)) = (chat["face"]["x"].as_f64(), chat["face"]["y"].as_f64(), chat["face"]["width"].as_f64(), chat["face"]["height"].as_f64())
                    && active_tab(browser).as_ref().is_some_and(|tab| tab["id"] == args["tab"])
                    && let Ok(photo) = browser.clip(x, y, width, height).await
                {
                    chat["photo"] = json!(format!("data:image/jpeg;base64,{photo}"));
                }
                if let Some(chat) = chat.as_object_mut() {
                    for field in ["box", "face", "files", "preview"] {
                        chat.remove(field);
                    }
                }
                Ok(json!({ "chat": chat }))
            }
            Order::Send { name, text, photo, dry } => {
                writable(browser)?;
                let photo = match photo {
                    Some(Photo::Local(name)) => Some(fotos::found(folder, profile, name)?),
                    Some(Photo::Web(url)) => Some(browser.fetched(url.as_str()).await?),
                    None => None,
                };
                self.send(browser, name, text, photo.as_deref(), dry).await
            }
            Order::Publish { listing, dry } => self.publish(browser, listing, dry).await,
        }
    }

    async fn state(&self, browser: &Browser) -> Result<Value, String> {
        let tab = active_tab(browser).ok_or("El navegador no tiene pestañas.")?;
        // Se abre la bandeja al arrancar. Si la persona se fue a otra página, se respeta lo que está viendo.
        if matches!(tab["url"].as_str(), Some("" | "about:blank") | None) && !browser.held() {
            if tab["loading"] != true {
                browser.goto(self.home).await?;
            }
            return Ok(json!("loading"));
        }
        self.eval(browser, CHAT, "state", &json!({ "tab": tab["id"] })).await
    }

    async fn open(&self, browser: &Browser, name: &str, most: u64) -> Result<Value, String> {
        writable(browser)?;
        let tab = active_tab(browser).ok_or("El navegador no tiene pestañas.")?;
        let opened = self.settled(browser, "open", &json!({ "name": name, "tab": tab["id"] })).await?;
        let id = opened["id"].as_str().ok_or("No se pudo identificar ese chat en la lista.")?;
        Ok(json!({ "id": id, "name": name, "most": most, "tab": tab["id"] }))
    }

    /// Lo que la página dice cuando termina lo que estaba haciendo: una carpeta que se abre, o una lista que se cambia
    /// por otra, toman un momento, y mientras tanto contesta que espera (`pending`).
    async fn settled(&self, browser: &Browser, action: &str, args: &Value) -> Result<Value, String> {
        let mut last = String::from("La lista de chats no terminó de cambiar.");
        for _ in 0..16 {
            let result = self.eval(browser, CHAT, action, args).await?;
            match result["pending"].as_str() {
                Some(pending) => last = pending.to_owned(),
                None => return Ok(result),
            }
            tokio::time::sleep(PAUSE * 2).await;
        }
        Err(last)
    }

    async fn view(&self, browser: &Browser, args: &Value) -> Result<Value, String> {
        let mut last = String::from("No se encontró el chat abierto.");
        for _ in 0..24 {
            match self.eval(browser, CHAT, "read", args).await {
                Ok(found) if found["messages"].is_array() => return Ok(found),
                Ok(found) => {
                    if let Some(pending) = found["pending"].as_str() {
                        last = pending.to_owned();
                    }
                }
                // Al abrir un chat a veces se cambia de documento entre que se pide una lectura y se ejecuta.
                Err(wrong) if wrong == "No se pudo leer esa página." || wrong.starts_with("Cannot find context") => {}
                Err(wrong) => return Err(wrong),
            }
            tokio::time::sleep(PAUSE).await;
        }
        Err(last)
    }

    async fn clear(&self, browser: &Browser, args: &Value) -> Result<bool, String> {
        writable(browser)?;
        let mut cleared = self.eval(browser, CHAT, "clear", args).await?;
        // La caja no se vació con una orden de la página (la de Facebook no lo hace), y la página dejó seleccionado lo
        // que esta orden escribió: se borra con una tecla de verdad, y se le pregunta de nuevo si quedó vacía.
        // Con una pausa antes de la tecla: la página tarda un momento en dar por suya la selección, y una tecla que
        // llega antes borra solo una letra. Si aún queda algo de lo escrito, se selecciona y se borra otra vez.
        for _ in 0..4 {
            if cleared != "keys" {
                break;
            }
            tokio::time::sleep(PAUSE * 3).await;
            browser.press("backspace")?;
            tokio::time::sleep(PAUSE * 2).await;
            cleared = self.eval(browser, CHAT, "clear", args).await?;
        }
        if cleared != true {
            return Err("No se pudo borrar lo escrito en ese chat. Revisa el borrador.".into());
        }
        tokio::time::sleep(PAUSE).await;
        Ok(empty_composer(&self.view(browser, args).await?))
    }

    async fn send(&self, browser: &Browser, name: &str, text: &str, photo: Option<&str>, dry: bool) -> Result<Value, String> {
        let mut args = self.open(browser, name, 60).await?;
        let before = self.view(browser, &args).await?;
        args["text"] = json!(text.replace("\r\n", "\n").replace('\r', "\n"));
        args["photo"] = json!(photo);
        args["dry"] = json!(dry);
        writable(browser)?;
        let typed = self.eval(browser, CHAT, "type", &args).await?;
        args["photo"] = json!(photo.is_some());
        tokio::time::sleep(PAUSE).await;
        let written = self.view(browser, &args).await;
        // Por letras y cifras (`same`): la caja pinta a su manera lo escrito (negritas sin asteriscos, párrafos, emojis).
        let correct = typed["typed"] == true && same(&typed["text"], &args["text"]) && written.as_ref().is_ok_and(|now| same(&now["box"]["text"], &args["text"]) && now["preview"] == args["photo"]);
        if !correct {
            return if self.clear(browser, &args).await == Ok(true) {
                Err("No quedó escrito o adjuntado como debía, y no se mandó.".into())
            } else {
                Err("No se mandó el mensaje. Revisa el borrador: no se pudo comprobar que quedara vacío.".into())
            };
        }
        if dry {
            let cleared = self.clear(browser, &args).await?;
            return if photo.is_some() {
                Ok(json!({ "shown": true, "discarded": cleared }))
            } else {
                Ok(json!({ "typed": true, "text": typed["text"], "cleared": cleared }))
            };
        }

        writable(browser)?;
        match self.eval(browser, CHAT, "send", &args).await {
            Ok(result) if result == true => {}
            // La página envía con Enter (Facebook): el cursor ya quedó al final de lo escrito, y se pulsa de verdad.
            Ok(result) if result["key"] == "enter" => {
                tokio::time::sleep(PAUSE).await;
                browser.press("enter")?;
            }
            Ok(_) => return Err("No se encontró el chat para enviar. Revisa el borrador.".into()),
            Err(wrong) => {
                let _ = self.clear(browser, &args).await;
                return Err(wrong);
            }
        }
        // Se pulsa una vez. Una demora puede ocurrir después de enviar, así que no se vuelve a pulsar.
        for _ in 0..24 {
            tokio::time::sleep(PAUSE).await;
            let now = self.eval(browser, CHAT, "read", &args).await?;
            if let Some(id) = sent(&before, &now, args["text"].as_str().unwrap_or_default(), photo.is_some()) {
                return Ok(json!({ "sent": id }));
            }
        }
        Err("No se pudo comprobar que el mensaje saliera. Mira el chat antes de volver a intentarlo.".into())
    }

    async fn publish(&self, browser: &Browser, listing: Value, dry: bool) -> Result<Value, String> {
        writable(browser)?;
        let tab = active_tab(browser).ok_or("El navegador no tiene pestañas.")?;
        let open = tab["url"].as_str().and_then(|url| Url::parse(url).ok()).is_some_and(|url| url[..url::Position::AfterPath].trim_end_matches('/') == CREATE);
        if !open {
            browser.goto(CREATE).await?;
            tokio::time::sleep(PAUSE).await;
        }
        let mut args = json!({ "listing": listing, "dry": dry, "tab": tab["id"] });
        let prepared = self.listing_step(browser, "prepare", &args, &tab["id"], "No se encontró el formulario del artículo en Marketplace.").await?;
        if prepared["reuse"] != true {
            let mut photos = Vec::new();
            if let Some(addresses) = args["listing"]["photos"].as_array() {
                for (index, address) in addresses.iter().enumerate() {
                    writable(browser)?;
                    same_tab(browser, &tab["id"])?;
                    let image = browser.fetched(address.as_str().unwrap_or_default()).await.map_err(|wrong| format!("Foto {}: {wrong}", index + 1))?;
                    photos.push(image);
                }
            }
            args["photos"] = json!(photos);
            writable(browser)?;
            if self.eval(browser, PUBLICAR, "fill", &args).await? != true {
                return Err("El formulario de Marketplace dejó de estar abierto.".into());
            }
            args.as_object_mut().unwrap().remove("photos");
        }
        let checked = self.listing_step(browser, "check", &args, &tab["id"], "No se pudo comprobar lo que quedó en el formulario de Marketplace.").await?;
        if dry {
            return Ok(json!({ "published": false, "filled": checked["filled"] }));
        }
        let clicked = self.listing_step(browser, "publish", &args, &tab["id"], "No se encontró el botón Publicar en Marketplace.").await?;
        if clicked["clicked"] != true {
            return Err("No se pudo pulsar Publicar. Revisa el formulario de Marketplace.".into());
        }
        for _ in 0..24 {
            tokio::time::sleep(PAUSE).await;
            if self.eval(browser, PUBLICAR, "success", &args).await? == true {
                return Ok(json!({ "published": true, "filled": checked["filled"] }));
            }
        }
        Err("No se pudo comprobar que el artículo se publicara. Revisa Marketplace antes de volver a intentarlo.".into())
    }

    async fn listing_step(&self, browser: &Browser, action: &str, args: &Value, tab: &Value, fallback: &str) -> Result<Value, String> {
        let mut last = fallback.to_owned();
        for _ in 0..24 {
            writable(browser)?;
            same_tab(browser, tab)?;
            let result = self.eval(browser, PUBLICAR, action, args).await?;
            match result["pending"].as_str() {
                Some(pending) => last = pending.to_owned(),
                None => return Ok(result),
            }
            tokio::time::sleep(PAUSE).await;
        }
        Err(last)
    }
}

fn active_tab(browser: &Browser) -> Option<Value> {
    browser.said()["tabs"].as_array()?.iter().find(|tab| tab["active"] == true).cloned()
}

fn same_tab(browser: &Browser, tab: &Value) -> Result<(), String> {
    if active_tab(browser).is_some_and(|active| &active["id"] == tab) { Ok(()) } else { Err("La pestaña cambió. Vuelve a la página del canal y revisa lo que quedó allí.".into()) }
}

fn writable(browser: &Browser) -> Result<(), String> {
    if browser.held() { Err("Tienes el control del navegador. Devuélvelo para que el canal pueda manejar la página.".into()) } else { Ok(()) }
}

fn empty_composer(chat: &Value) -> bool {
    chat["box"]["text"].as_str().is_some_and(|text| text.trim().is_empty()) && chat["preview"] == false && chat["files"] == 0
}

/// Si dos textos dicen lo mismo, por sus letras y cifras (como `bare` de whatsapp.rs y de dom.js): una caja de chat
/// pinta a su manera lo que se le escribe, y lo que se lee de vuelta no es letra por letra lo que se escribió.
fn same(one: &Value, other: &Value) -> bool {
    let bare = |text: &str| text.chars().filter(|letter| letter.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    match (one.as_str(), other.as_str()) {
        (Some(one), Some(other)) => bare(one) == bare(other),
        _ => false,
    }
}

fn sent<'a>(before: &Value, now: &'a Value, text: &str, photo: bool) -> Option<&'a str> {
    let last = now["messages"].as_array()?.last()?;
    let id = last["id"].as_str()?;
    // Una foto enviada se lee como foto o, donde la página no deja reconocerla, como algo que no es texto: no como un texto.
    let matches = if photo { last["kind"] == "photo" || last["kind"] == "other" } else { same(&last["text"], &json!(text)) };
    (matches && last["out"] == true && empty_composer(now) && !before["messages"].as_array()?.iter().any(|one| one["id"] == id)).then_some(id)
}

fn photo_url(value: &Value) -> Result<Url, String> {
    value.as_str().and_then(|url| Url::parse(url.trim()).ok()).filter(|url| url.scheme() == "https" && url.has_host() && url.username().is_empty() && url.password().is_none()).ok_or_else(|| "Cada foto de la web debe llevar una dirección https sin usuario ni contraseña.".into())
}

fn price(value: &Value) -> Result<String, String> {
    let value = value.as_str().map_or_else(|| value.to_string(), |text| text.trim().replace(',', "."));
    let (whole, cents) = value.split_once('.').unwrap_or((&value, ""));
    let digits = |text: &str| text.bytes().all(|one| one.is_ascii_digit());
    if whole.is_empty() || whole.len() > 12 || !digits(whole) || !digits(cents) || cents.len() > 2 || value.ends_with('.') {
        return Err("Escribe un precio válido, con hasta dos decimales.".into());
    }
    Ok(value)
}

fn listing(raw: &Value) -> Result<Value, String> {
    let text = |field: &str, label: &str| raw[field].as_str().map(str::trim).filter(|text| !text.is_empty()).ok_or_else(|| format!("Falta {label} del artículo."));
    let photos = raw["photos"].as_array().filter(|photos| photos.len() <= 10).ok_or("Da una lista de hasta diez fotos para el artículo.")?;
    let photos: Vec<String> = photos.iter().map(|photo| photo_url(photo).map(Into::into)).collect::<Result<_, _>>()?;
    let mut result = json!({ "title": text("title", "el título")?, "price": price(&raw["price"])?, "description": text("description", "la descripción")?.replace("\r\n", "\n").replace('\r', "\n"), "photos": photos });
    for (field, label) in [("category", "la categoría"), ("condition", "el estado")] {
        if !raw[field].is_null() {
            result[field] = json!(text(field, label)?);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escribir_y_publicar_quedan_en_seco_por_defecto() {
        let channel = Canal::named("mp").unwrap();
        assert!(matches!(channel.order("send", &json!({ "chat": "Ana", "text": "Hola" })), Ok(Order::Send { dry: true, .. })));
        assert!(matches!(channel.order("send", &json!({ "chat": "Ana", "text": "Hola", "dry": "false" })), Ok(Order::Send { dry: true, .. })));
        assert!(matches!(channel.order("send", &json!({ "chat": "Ana", "text": "Hola", "dry": false })), Ok(Order::Send { dry: false, .. })));
        let listing = json!({ "title": "Mesa", "price": 30, "description": "De madera", "photos": [] });
        assert!(matches!(channel.order("publish", &json!({ "listing": listing })), Ok(Order::Publish { dry: true, .. })));
        assert!(matches!(channel.order("publish", &json!({ "listing": listing, "dry": false })), Ok(Order::Publish { dry: false, .. })));
        assert!(Canal::named("ig").unwrap().order("publish", &json!({ "listing": listing })).is_err());
    }

    #[test]
    fn se_revisan_los_datos_antes_de_abrir_una_pagina() {
        let channel = Canal::named("ms").unwrap();
        assert!(channel.order("read", &json!({ "chat": " " })).is_err());
        assert!(matches!(channel.order("read", &json!({ "chat": "Ana", "most": 80 })), Ok(Order::Read { most: 60, .. })));
        assert!(channel.order("send", &json!({ "chat": "Ana", "text": "x".repeat(4001) })).is_err());
        assert!(channel.order("send", &json!({ "chat": "Ana", "text": "Hola", "image": "file:///c:/foto.jpg" })).is_err());
        let raw = json!({ "title": " Mesa ", "price": "22,50", "description": "De madera", "condition": "Usado", "photos": ["https://ejemplo.com/mesa.jpg"] });
        assert_eq!(listing(&raw).unwrap(), json!({ "title": "Mesa", "price": "22.50", "description": "De madera", "condition": "Usado", "photos": ["https://ejemplo.com/mesa.jpg"] }));
        for invalid in [json!(-1), json!("1.234"), json!("5 USD"), json!(true), Value::Null] {
            assert!(price(&invalid).is_err());
        }
        assert!(photo_url(&json!("https://ana:secreto@ejemplo.com/foto.jpg")).is_err());
    }

    #[test]
    fn solo_se_confirma_un_mensaje_propio_y_nuevo_con_la_caja_vacia() {
        let before = json!({ "messages": [{ "id": "antes" }] });
        let mut now = json!({ "box": { "text": "" }, "preview": false, "files": 0, "messages": [{ "id": "nuevo", "text": "Hola", "out": true }] });
        assert_eq!(sent(&before, &now, "Hola", false), Some("nuevo"));
        assert_eq!(sent(&before, &now, "Otro texto", false), None);
        now["messages"][0]["id"] = json!("antes");
        assert_eq!(sent(&before, &now, "Hola", false), None);
        now["messages"][0]["id"] = json!("otro");
        now["box"] = Value::Null;
        assert_eq!(sent(&before, &now, "Hola", false), None);
    }
}
