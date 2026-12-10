//! Las fotos de los productos de un negocio que están en este equipo y no en la web: archivos JPEG en la carpeta
//! `fotos/<perfil>/` de lo que el programa guarda, cada uno con el nombre de su producto (en minúsculas, sin tildes y
//! con guiones: `khamrah-dukhan.jpg`). Un bot pide una por el nombre del producto, y se manda tal cual está.

use std::fs;
use std::path::{Path, PathBuf};

/// Lo más que pesa una foto que se manda: lo que pase de ahí no es una foto de catálogo.
const HEAVIEST: u64 = 6 * 1024 * 1024;

/// Dónde están las fotos de un perfil.
pub fn home(folder: &Path, profile: &str) -> PathBuf {
    folder.join("fotos").join(profile)
}

/// El nombre de un producto, como se llama su archivo: en minúsculas, sin tildes, y con un guion donde no hay letra ni cifra.
pub fn slug(name: &str) -> String {
    let mut said = String::new();
    for letter in name.chars().flat_map(char::to_lowercase) {
        let plain = match letter {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            other => other,
        };
        if plain.is_ascii_alphanumeric() {
            said.push(plain);
        } else if !said.ends_with('-') {
            said.push('-');
        }
    }
    said.trim_matches('-').to_owned()
}

/// La foto de un producto, por su nombre, como JPEG en base64. Por su nombre exacto; y si no, la del único producto
/// cuyo nombre lo contiene o está contenido en él (un bot que escribe «Khamrah» por «KHAMRAH DUKHAN» no, si hay dos).
pub fn found(folder: &Path, profile: &str, name: &str) -> Result<String, String> {
    let wanted = slug(name);
    if wanted.is_empty() {
        return Err("No se dijo de qué producto es la foto.".into());
    }
    let home = home(folder, profile);
    let none = || format!("No hay foto de «{name}» en este equipo.");
    let exact = home.join(format!("{wanted}.jpg"));
    let file = if exact.is_file() {
        exact
    } else {
        let all = fs::read_dir(&home).map_err(|_| none())?;
        let named: Vec<(String, PathBuf)> = all
            .filter_map(Result::ok)
            .map(|one| one.path())
            .filter(|path| path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jpg")))
            .filter_map(|path| Some((path.file_stem()?.to_str()?.to_owned(), path)))
            .collect();
        let near: Vec<&(String, PathBuf)> = named.iter().filter(|(stem, _)| within(stem, &wanted) || within(&wanted, stem)).collect();
        match near[..] {
            [one] => one.1.clone(),
            _ => return Err(none()),
        }
    };
    if fs::metadata(&file).map_err(|_| none())?.len() > HEAVIEST {
        return Err(format!("La foto de «{name}» pesa demasiado para mandarla."));
    }
    Ok(coded(&fs::read(&file).map_err(|_| none())?))
}

/// Si un nombre está en otro, palabra por palabra: «khamrah» en «khamrah-dukhan», no «ame» en «game-of-spades».
fn within(whole: &str, part: &str) -> bool {
    format!("-{whole}-").contains(&format!("-{part}-"))
}

/// Unos bytes, en base64.
fn coded(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut said = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let all = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        said.push(LETTERS[(all >> 18) as usize & 63] as char);
        said.push(LETTERS[(all >> 12) as usize & 63] as char);
        said.push(if chunk.len() > 1 { LETTERS[(all >> 6) as usize & 63] as char } else { '=' });
        said.push(if chunk.len() > 2 { LETTERS[all as usize & 63] as char } else { '=' });
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_nombre_se_vuelve_el_de_su_archivo() {
        assert_eq!(slug("KHAMRAH DUKHAN"), "khamrah-dukhan");
        assert_eq!(slug("  One Million Privé "), "one-million-prive");
        assert_eq!(slug("ODYSSEY LI´CHI LUSH"), "odyssey-li-chi-lush");
        assert_eq!(slug("212 VIP · Rosé"), "212-vip-rose");
    }

    #[test]
    fn unos_bytes_se_dicen_en_base64() {
        assert_eq!(coded(b""), "");
        assert_eq!(coded(b"f"), "Zg==");
        assert_eq!(coded(b"fo"), "Zm8=");
        assert_eq!(coded(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn un_nombre_esta_en_otro_por_palabras() {
        assert!(within("khamrah-dukhan", "khamrah"));
        assert!(!within("game-of-spades", "ame"));
    }

    #[test]
    fn la_foto_se_halla_por_su_nombre() {
        let folder = std::env::temp_dir().join(format!("navegador-fotos-{}", std::process::id()));
        let home = home(&folder, "perfil");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("khamrah.jpg"), b"a").unwrap();
        fs::write(home.join("khamrah-dukhan.jpg"), b"b").unwrap();
        fs::write(home.join("yara.jpg"), b"c").unwrap();
        assert_eq!(found(&folder, "perfil", "Khamrah").unwrap(), coded(b"a"));
        assert_eq!(found(&folder, "perfil", "KHAMRAH DUKHAN").unwrap(), coded(b"b"));
        // Por parte del nombre, solo si no hay duda de cuál es.
        assert_eq!(found(&folder, "perfil", "Yara de Lattafa").unwrap(), coded(b"c"));
        fs::write(home.join("light-blue-mujer.jpg"), b"d").unwrap();
        fs::write(home.join("light-blue-hombre.jpg"), b"e").unwrap();
        assert!(found(&folder, "perfil", "Light Blue").is_err());
        assert_eq!(found(&folder, "perfil", "LIGHT BLUE HOMBRE").unwrap(), coded(b"e"));
        assert!(found(&folder, "perfil", "Asad").is_err());
        assert!(found(&folder, "otro", "Yara").is_err());
        let _ = fs::remove_dir_all(&folder);
    }
}
