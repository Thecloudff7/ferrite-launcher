//! Lista de servidores de una instancia: `servers.dat`, NBT sin comprimir.
//!
//! Solo se editan nombre y dirección; el resto de campos de cada servidor (icono,
//! `acceptTextures`, `hidden`…) se conserva tal cual, igual que las entradas que
//! este módulo no entiende.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Árbol NBT mínimo (formato Java, big-endian).
#[derive(Debug, Clone, PartialEq)]
pub enum Nbt {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(String),
    /// Tipo de los elementos + elementos.
    List(u8, Vec<Nbt>),
    Compound(Vec<(String, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Nbt {
    fn id(&self) -> u8 {
        match self {
            Nbt::Byte(_) => 1,
            Nbt::Short(_) => 2,
            Nbt::Int(_) => 3,
            Nbt::Long(_) => 4,
            Nbt::Float(_) => 5,
            Nbt::Double(_) => 6,
            Nbt::ByteArray(_) => 7,
            Nbt::String(_) => 8,
            Nbt::List(..) => 9,
            Nbt::Compound(_) => 10,
            Nbt::IntArray(_) => 11,
            Nbt::LongArray(_) => 12,
        }
    }
}

fn bad(msg: &str) -> Error {
    Error::Other(format!("servers.dat no es válido: {msg}"))
}

struct Reader<'a> {
    b: &'a [u8],
    depth: u32,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.b.len() < n {
            return Err(bad("termina antes de tiempo"));
        }
        let (a, rest) = self.b.split_at(n);
        self.b = rest;
        Ok(a)
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N]> {
        Ok(self.take(N)?.try_into().expect("longitud comprobada"))
    }
    fn len(&mut self) -> Result<usize> {
        let n = i32::from_be_bytes(self.arr()?);
        usize::try_from(n).map_err(|_| bad("longitud negativa"))
    }
    fn string(&mut self) -> Result<String> {
        let n = u16::from_be_bytes(self.arr()?) as usize;
        // NBT usa "modified UTF-8"; para texto normal coincide con UTF-8.
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn payload(&mut self, id: u8) -> Result<Nbt> {
        Ok(match id {
            1 => Nbt::Byte(i8::from_be_bytes(self.arr()?)),
            2 => Nbt::Short(i16::from_be_bytes(self.arr()?)),
            3 => Nbt::Int(i32::from_be_bytes(self.arr()?)),
            4 => Nbt::Long(i64::from_be_bytes(self.arr()?)),
            5 => Nbt::Float(f32::from_be_bytes(self.arr()?)),
            6 => Nbt::Double(f64::from_be_bytes(self.arr()?)),
            7 => {
                let n = self.len()?;
                Nbt::ByteArray(self.take(n)?.iter().map(|&b| b as i8).collect())
            }
            8 => Nbt::String(self.string()?),
            9 => {
                let t = self.arr::<1>()?[0];
                let n = self.len()?;
                if n > self.b.len() && t != 0 {
                    return Err(bad("lista demasiado larga"));
                }
                self.depth += 1;
                if self.depth > 64 {
                    return Err(bad("demasiado anidado"));
                }
                let mut items = Vec::new();
                for _ in 0..n {
                    items.push(self.payload(t)?);
                }
                self.depth -= 1;
                Nbt::List(t, items)
            }
            10 => {
                self.depth += 1;
                if self.depth > 64 {
                    return Err(bad("demasiado anidado"));
                }
                let mut fields = Vec::new();
                loop {
                    let t = self.arr::<1>()?[0];
                    if t == 0 {
                        break;
                    }
                    let name = self.string()?;
                    fields.push((name, self.payload(t)?));
                }
                self.depth -= 1;
                Nbt::Compound(fields)
            }
            11 => {
                let n = self.len()?;
                let raw = self.take(n.checked_mul(4).ok_or_else(|| bad("tamaño"))?)?;
                Nbt::IntArray(
                    raw.chunks(4)
                        .map(|c| i32::from_be_bytes(c.try_into().unwrap()))
                        .collect(),
                )
            }
            12 => {
                let n = self.len()?;
                let raw = self.take(n.checked_mul(8).ok_or_else(|| bad("tamaño"))?)?;
                Nbt::LongArray(
                    raw.chunks(8)
                        .map(|c| i64::from_be_bytes(c.try_into().unwrap()))
                        .collect(),
                )
            }
            _ => return Err(bad("tipo de etiqueta desconocido")),
        })
    }
}

fn put_string(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let n = b.len().min(u16::MAX as usize);
    out.extend((n as u16).to_be_bytes());
    out.extend(&b[..n]);
}

fn write_payload(out: &mut Vec<u8>, v: &Nbt) {
    match v {
        Nbt::Byte(x) => out.extend(x.to_be_bytes()),
        Nbt::Short(x) => out.extend(x.to_be_bytes()),
        Nbt::Int(x) => out.extend(x.to_be_bytes()),
        Nbt::Long(x) => out.extend(x.to_be_bytes()),
        Nbt::Float(x) => out.extend(x.to_be_bytes()),
        Nbt::Double(x) => out.extend(x.to_be_bytes()),
        Nbt::ByteArray(a) => {
            out.extend((a.len() as i32).to_be_bytes());
            out.extend(a.iter().map(|&b| b as u8));
        }
        Nbt::String(s) => put_string(out, s),
        Nbt::List(t, items) => {
            out.push(if items.is_empty() { 0 } else { *t });
            out.extend((items.len() as i32).to_be_bytes());
            items.iter().for_each(|i| write_payload(out, i));
        }
        Nbt::Compound(fields) => {
            for (name, v) in fields {
                out.push(v.id());
                put_string(out, name);
                write_payload(out, v);
            }
            out.push(0);
        }
        Nbt::IntArray(a) => {
            out.extend((a.len() as i32).to_be_bytes());
            a.iter().for_each(|x| out.extend(x.to_be_bytes()));
        }
        Nbt::LongArray(a) => {
            out.extend((a.len() as i32).to_be_bytes());
            a.iter().for_each(|x| out.extend(x.to_be_bytes()));
        }
    }
}

/// Lee un NBT con raíz compuesta. Acepta gzip por si otra herramienta lo comprimió.
pub fn parse(bytes: &[u8]) -> Result<Vec<(String, Nbt)>> {
    let owned;
    let bytes = if bytes.starts_with(&[0x1f, 0x8b]) {
        use std::io::Read;
        let mut v = Vec::new();
        flate2::read::GzDecoder::new(bytes)
            .read_to_end(&mut v)
            .map_err(|_| bad("gzip dañado"))?;
        owned = v;
        &owned[..]
    } else {
        bytes
    };
    let mut r = Reader { b: bytes, depth: 0 };
    if r.arr::<1>()?[0] != 10 {
        return Err(bad("la raíz no es un compuesto"));
    }
    r.string()?;
    match r.payload(10)? {
        Nbt::Compound(f) => Ok(f),
        _ => unreachable!(),
    }
}

pub fn serialize(root: &[(String, Nbt)]) -> Vec<u8> {
    let mut out = vec![10];
    put_string(&mut out, "");
    write_payload(&mut out, &Nbt::Compound(root.to_vec()));
    out
}

// ---- Lista de servidores ----

/// Servidor tal como lo ve la interfaz.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Server {
    /// Posición en el archivo; sirve para conservar los campos que no se editan.
    pub index: usize,
    pub name: String,
    pub ip: String,
}

/// Lo que devuelve la interfaz al guardar: `index` = entrada original (si la hay).
#[derive(Debug, Clone, Deserialize)]
pub struct ServerInput {
    pub index: Option<usize>,
    pub name: String,
    pub ip: String,
}

fn field<'a>(c: &'a [(String, Nbt)], key: &str) -> Option<&'a Nbt> {
    c.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn set_string(c: &mut Vec<(String, Nbt)>, key: &str, val: &str) {
    match c.iter_mut().find(|(k, _)| k == key) {
        Some((_, v)) => *v = Nbt::String(val.to_owned()),
        None => c.push((key.to_owned(), Nbt::String(val.to_owned()))),
    }
}

fn entries(root: &[(String, Nbt)]) -> Vec<Vec<(String, Nbt)>> {
    match field(root, "servers") {
        Some(Nbt::List(_, items)) => items
            .iter()
            .filter_map(|i| match i {
                Nbt::Compound(c) => Some(c.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

async fn read_root(path: &Path) -> Result<Vec<(String, Nbt)>> {
    match tokio::fs::read(path).await {
        Ok(b) if b.is_empty() => Ok(Vec::new()),
        Ok(b) => parse(&b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.into()),
    }
}

/// Servidores de `servers.dat`; vacío si el archivo no existe.
pub async fn load(path: &Path) -> Result<Vec<Server>> {
    let root = read_root(path).await?;
    Ok(entries(&root)
        .iter()
        .enumerate()
        .map(|(index, c)| {
            let text = |k| match field(c, k) {
                Some(Nbt::String(s)) => s.clone(),
                _ => String::new(),
            };
            Server {
                index,
                name: text("name"),
                ip: text("ip"),
            }
        })
        .collect())
}

/// Guarda la lista en el orden recibido. La versión anterior queda en `servers.dat_old`,
/// como hace el propio Minecraft.
pub async fn save(path: &Path, list: &[ServerInput]) -> Result<Vec<Server>> {
    let mut root = read_root(path).await?;
    let old = entries(&root);
    let mut items = Vec::new();
    for s in list {
        let (name, ip) = (s.name.trim(), s.ip.trim());
        if ip.is_empty() {
            return Err(Error::Other(format!("«{name}» necesita una dirección")));
        }
        let mut c = s
            .index
            .and_then(|i| old.get(i).cloned())
            .unwrap_or_else(|| vec![("hidden".to_owned(), Nbt::Byte(0))]);
        set_string(&mut c, "name", if name.is_empty() { ip } else { name });
        set_string(&mut c, "ip", ip);
        items.push(Nbt::Compound(c));
    }
    let value = Nbt::List(10, items);
    match root.iter_mut().find(|(k, _)| k == "servers") {
        Some((_, v)) => *v = value,
        None => root.push(("servers".to_owned(), value)),
    }
    if let Ok(prev) = tokio::fs::read(path).await {
        let mut backup = path.as_os_str().to_owned();
        backup.push("_old");
        let _ = tokio::fs::write(backup, prev).await;
    }
    if let Some(dir) = path.parent() {
        tokio::fs::create_dir_all(dir).await?;
    }
    crate::download::write_atomic(path, &serialize(&root)).await?;
    load(path).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(index: Option<usize>, name: &str, ip: &str) -> ServerInput {
        ServerInput {
            index,
            name: name.into(),
            ip: ip.into(),
        }
    }

    #[test]
    fn nbt_roundtrip_all_types() {
        let root = vec![
            ("a".to_owned(), Nbt::Byte(-3)),
            ("l".to_owned(), Nbt::List(3, vec![Nbt::Int(1), Nbt::Int(2)])),
            (
                "c".to_owned(),
                Nbt::Compound(vec![("s".into(), Nbt::String("ñandú".into()))]),
            ),
            ("x".to_owned(), Nbt::LongArray(vec![1, -2])),
            ("f".to_owned(), Nbt::Double(1.5)),
        ];
        assert_eq!(parse(&serialize(&root)).unwrap(), root);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(b"hola").is_err());
        assert!(parse(&[10, 0, 0, 1, 0, 1, b'a']).is_err());
        assert!(parse(&[]).is_err());
    }

    #[tokio::test]
    async fn missing_file_is_empty() {
        let d = tempfile::tempdir().unwrap();
        assert!(
            load(&d.path().join("servers.dat"))
                .await
                .unwrap()
                .is_empty()
        );
    }

    #[tokio::test]
    async fn add_edit_reorder_delete_keeps_extra_fields() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("servers.dat");
        let saved = save(
            &p,
            &[
                input(None, "Uno", "uno.example"),
                input(None, "Dos", "dos.example:25570"),
            ],
        )
        .await
        .unwrap();
        assert_eq!(
            saved.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["Uno", "Dos"]
        );

        // Un campo que añade el juego (icono) debe sobrevivir a la edición.
        let mut root = read_root(&p).await.unwrap();
        if let Some((_, Nbt::List(_, items))) = root.iter_mut().find(|(k, _)| k == "servers")
            && let Nbt::Compound(c) = &mut items[0]
        {
            c.push(("icon".into(), Nbt::String("iVBOR".into())));
        }
        tokio::fs::write(&p, serialize(&root)).await.unwrap();

        // Reordenar + renombrar el primero + borrar nada + añadir uno
        let saved = save(
            &p,
            &[
                input(Some(1), "Dos", "dos.example:25570"),
                input(Some(0), "Uno bis", "uno.example"),
                input(None, "", "tres.example"),
            ],
        )
        .await
        .unwrap();
        assert_eq!(saved[1].name, "Uno bis");
        assert_eq!(saved[2].name, "tres.example");
        let root = read_root(&p).await.unwrap();
        let first = &entries(&root)[1];
        assert_eq!(field(first, "icon"), Some(&Nbt::String("iVBOR".into())));
        assert!(d.path().join("servers.dat_old").exists());

        // Borrar
        let saved = save(&p, &[input(Some(2), "tres", "tres.example")])
            .await
            .unwrap();
        assert_eq!(saved.len(), 1);
        assert!(save(&p, &[input(None, "x", "  ")]).await.is_err());
    }

    #[tokio::test]
    async fn reads_gzip_and_unknown_root_fields() {
        use std::io::Write;
        let root = vec![("extra".to_owned(), Nbt::Int(7))];
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&serialize(&root)).unwrap();
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("servers.dat");
        tokio::fs::write(&p, gz.finish().unwrap()).await.unwrap();
        assert!(load(&p).await.unwrap().is_empty());
        save(&p, &[input(None, "A", "a.example")]).await.unwrap();
        assert!(field(&read_root(&p).await.unwrap(), "extra").is_some());
    }
}
