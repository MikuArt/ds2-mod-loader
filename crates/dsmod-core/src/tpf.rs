//! Lecture des packs de textures TexMod (`.tpf`).
//!
//! Un `.tpf` est une archive ZIP chiffrée (ZipCrypto, mot de passe fixe) dont tous
//! les octets ont ensuite été XORés avec `0x3FA43FA4`. Elle contient des `.dds` et
//! un `texmod.def` qui associe chaque empreinte de texture (CRC32) à un fichier.
//! Les `.zip` non chiffrés avec la même structure sont aussi acceptés.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;

const TPF_XOR: u32 = 0x3FA4_3FA4;

/// Mot de passe ZIP commun à tous les `.tpf` (issu de TPFcreate / uMod).
const TPF_PASSWORD: [u8; 42] = [
    0x73, 0x2A, 0x63, 0x7D, 0x5F, 0x0A, 0xA6, 0xBD, 0x7D, 0x65, 0x7E, 0x67, 0x61, 0x2A, 0x7F,
    0x7F, 0x74, 0x61, 0x67, 0x5B, 0x60, 0x70, 0x45, 0x74, 0x5C, 0x22, 0x74, 0x5D, 0x6E, 0x6A,
    0x73, 0x41, 0x77, 0x6E, 0x46, 0x47, 0x77, 0x49, 0x0C, 0x4B, 0x46, 0x6F,
];

/// Une texture de remplacement : l'empreinte de la texture d'origine et le fichier à charger.
#[derive(Debug, Clone)]
pub struct Texture {
    pub hash: u32,
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct TexturePack {
    pub textures: Vec<Texture>,
    /// Lignes ou fichiers ignorés, pour le diagnostic.
    pub skipped: Vec<String>,
}

#[derive(Debug)]
pub enum TpfError {
    Io(std::io::Error),
    Format(String),
}

impl fmt::Display for TpfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TpfError::Io(e) => write!(f, "lecture impossible : {e}"),
            TpfError::Format(m) => write!(f, "archive invalide : {m}"),
        }
    }
}

impl std::error::Error for TpfError {}

impl From<std::io::Error> for TpfError {
    fn from(e: std::io::Error) -> Self {
        TpfError::Io(e)
    }
}

fn format_err(msg: impl Into<String>) -> TpfError {
    TpfError::Format(msg.into())
}

pub fn read_file(path: &Path) -> Result<TexturePack, TpfError> {
    read_bytes(std::fs::read(path)?)
}

pub fn read_bytes(mut bytes: Vec<u8>) -> Result<TexturePack, TpfError> {
    let encrypted = !bytes.starts_with(b"PK\x03\x04");
    if encrypted {
        unxor(&mut bytes);
    }
    let password = if encrypted { Some(&TPF_PASSWORD[..]) } else { None };
    let files = read_zip(&bytes, password)?;
    Ok(build_pack(files))
}

fn unxor(buf: &mut [u8]) {
    let mut words = buf.chunks_exact_mut(4);
    for w in &mut words {
        let v = u32::from_le_bytes([w[0], w[1], w[2], w[3]]) ^ TPF_XOR;
        w.copy_from_slice(&v.to_le_bytes());
    }
    for b in words.into_remainder() {
        *b ^= TPF_XOR as u8;
    }
}

// ---------------------------------------------------------------------------
// texmod.def
// ---------------------------------------------------------------------------

fn build_pack(files: Vec<(String, Vec<u8>)>) -> TexturePack {
    let mut pack = TexturePack::default();
    let def = files
        .iter()
        .position(|(name, _)| base_name(name).eq_ignore_ascii_case("texmod.def"));

    let Some(def_index) = def else {
        // Sans texmod.def, l'empreinte est dans le nom : `Jeu_0x1A2B3C4D.dds`.
        for (name, data) in files {
            match hash_in_name(&name) {
                Some(hash) => pack.textures.push(Texture { hash, name, data }),
                None => pack.skipped.push(name),
            }
        }
        return pack;
    };

    let def_text = String::from_utf8_lossy(&files[def_index].1).into_owned();
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (i, (name, _)) in files.iter().enumerate() {
        by_name.entry(normalize(name)).or_insert(i);
        by_name.entry(base_name(name).to_ascii_lowercase()).or_insert(i);
    }

    // Le texmod.def se termine souvent par des octets nuls de remplissage.
    let lines = def_text
        .lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || c == '\0'))
        .filter(|l| !l.is_empty());
    for line in lines {
        let parsed = line.split_once('|').and_then(|(hash, file)| {
            let hash = parse_hash(hash.trim())?;
            let file = file.trim();
            let index = by_name
                .get(&normalize(file))
                .or_else(|| by_name.get(&base_name(file).to_ascii_lowercase()))?;
            Some((hash, *index))
        });
        match parsed {
            Some((hash, i)) => pack.textures.push(Texture {
                hash,
                name: files[i].0.clone(),
                data: files[i].1.clone(),
            }),
            None => pack.skipped.push(line.to_owned()),
        }
    }
    pack
}

fn normalize(name: &str) -> String {
    let n = name.replace('\\', "/").to_ascii_lowercase();
    n.trim_start_matches("./").to_owned()
}

fn base_name(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn parse_hash(s: &str) -> Option<u32> {
    let hex = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X"))?;
    // uMod écrit parfois des empreintes sur 64 bits : la partie basse est le CRC32 TexMod.
    let value = u64::from_str_radix(hex, 16).ok()?;
    Some(value as u32)
}

fn hash_in_name(name: &str) -> Option<u32> {
    let lower = base_name(name).to_ascii_lowercase();
    let start = lower.rfind("0x")?;
    let hex: String = lower[start + 2..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    if hex.len() != 8 {
        return None;
    }
    u32::from_str_radix(&hex, 16).ok()
}

// ---------------------------------------------------------------------------
// ZIP (répertoire central, méthodes stored/deflate, ZipCrypto)
// ---------------------------------------------------------------------------

fn u16_at(b: &[u8], at: usize) -> Result<u16, TpfError> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| format_err("fin de fichier inattendue"))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, TpfError> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| format_err("fin de fichier inattendue"))
}

fn read_zip(buf: &[u8], password: Option<&[u8]>) -> Result<Vec<(String, Vec<u8>)>, TpfError> {
    // Des octets parasites suivent souvent l'archive : on cherche la fin du répertoire en partant de la fin.
    let eocd = buf
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .ok_or_else(|| format_err("pas de répertoire ZIP"))?;
    let count = u16_at(buf, eocd + 10)? as usize;
    let mut at = u32_at(buf, eocd + 16)? as usize;

    let mut files = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(buf, at)? != 0x0201_4b50 {
            return Err(format_err("répertoire ZIP corrompu"));
        }
        let flags = u16_at(buf, at + 8)?;
        let method = u16_at(buf, at + 10)?;
        let crc = u32_at(buf, at + 16)?;
        let packed_len = u32_at(buf, at + 20)? as usize;
        let name_len = u16_at(buf, at + 28)? as usize;
        let extra_len = u16_at(buf, at + 30)? as usize;
        let comment_len = u16_at(buf, at + 32)? as usize;
        let local = u32_at(buf, at + 42)? as usize;
        let name_bytes = buf
            .get(at + 46..at + 46 + name_len)
            .ok_or_else(|| format_err("nom de fichier tronqué"))?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        at += 46 + name_len + extra_len + comment_len;

        if name.ends_with('/') {
            continue;
        }

        if u32_at(buf, local)? != 0x0403_4b50 {
            return Err(format_err(format!("{name} : en-tête local invalide")));
        }
        let data_at = local + 30 + u16_at(buf, local + 26)? as usize + u16_at(buf, local + 28)? as usize;
        let mut data = buf
            .get(data_at..data_at + packed_len)
            .ok_or_else(|| format_err(format!("{name} : données tronquées")))?
            .to_vec();

        if flags & 1 != 0 {
            let pw = password.ok_or_else(|| format_err(format!("{name} : chiffré sans mot de passe connu")))?;
            data = zipcrypto_decrypt(pw, &data)?;
        }

        let content = match method {
            0 => data,
            8 => miniz_oxide::inflate::decompress_to_vec(&data)
                .map_err(|e| format_err(format!("{name} : décompression impossible ({e:?})")))?,
            m => return Err(format_err(format!("{name} : compression {m} non gérée"))),
        };
        if crc32fast::hash(&content) != crc {
            return Err(format_err(format!("{name} : CRC incorrect")));
        }
        files.push((name, content));
    }
    Ok(files)
}

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

static CRC_TABLE: [u32; 256] = crc_table();

fn crc_byte(crc: u32, b: u8) -> u32 {
    CRC_TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8)
}

/// Clés du chiffrement ZIP « traditionnel » de PKWARE.
struct ZipCrypto([u32; 3]);

impl ZipCrypto {
    fn new(password: &[u8]) -> Self {
        let mut z = ZipCrypto([0x1234_5678, 0x2345_6789, 0x3456_7890]);
        for &b in password {
            z.update(b);
        }
        z
    }

    fn update(&mut self, plain: u8) {
        let k = &mut self.0;
        k[0] = crc_byte(k[0], plain);
        k[1] = k[1].wrapping_add(k[0] & 0xFF).wrapping_mul(134_775_813).wrapping_add(1);
        k[2] = crc_byte(k[2], (k[1] >> 24) as u8);
    }

    fn stream_byte(&self) -> u8 {
        let t = (self.0[2] | 2) as u16;
        (t.wrapping_mul(t ^ 1) >> 8) as u8
    }

    fn decrypt(&mut self, c: u8) -> u8 {
        let p = c ^ self.stream_byte();
        self.update(p);
        p
    }

    #[cfg(test)]
    fn encrypt(&mut self, p: u8) -> u8 {
        let c = p ^ self.stream_byte();
        self.update(p);
        c
    }
}

fn zipcrypto_decrypt(password: &[u8], data: &[u8]) -> Result<Vec<u8>, TpfError> {
    if data.len() < 12 {
        return Err(format_err("en-tête de chiffrement manquant"));
    }
    let mut z = ZipCrypto::new(password);
    let mut out: Vec<u8> = data.iter().map(|&c| z.decrypt(c)).collect();
    out.drain(..12);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Construit une archive ZIP minimale ; `password` active ZipCrypto.
    fn make_zip(files: &[(&str, &[u8], bool)], password: Option<&[u8]>) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, content, deflate) in files {
            let crc = crc32fast::hash(content);
            let mut data = if *deflate {
                miniz_oxide::deflate::compress_to_vec(content, 6)
            } else {
                content.to_vec()
            };
            let mut flags = 0u16;
            if let Some(pw) = password {
                flags = 1;
                let mut z = ZipCrypto::new(pw);
                let mut header = [0x55u8; 12];
                header[11] = (crc >> 24) as u8;
                let mut enc: Vec<u8> = header.iter().map(|&b| z.encrypt(b)).collect();
                enc.extend(data.iter().map(|&b| z.encrypt(b)));
                data = enc;
            }
            let method: u16 = if *deflate { 8 } else { 0 };
            let offset = out.len() as u32;

            out.extend(0x0403_4b50u32.to_le_bytes());
            out.extend(20u16.to_le_bytes());
            out.extend(flags.to_le_bytes());
            out.extend(method.to_le_bytes());
            out.extend([0u8; 4]);
            out.extend(crc.to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend((content.len() as u32).to_le_bytes());
            out.extend((name.len() as u16).to_le_bytes());
            out.extend(0u16.to_le_bytes());
            out.extend(name.as_bytes());
            out.extend(&data);

            central.extend(0x0201_4b50u32.to_le_bytes());
            central.extend(20u16.to_le_bytes());
            central.extend(20u16.to_le_bytes());
            central.extend(flags.to_le_bytes());
            central.extend(method.to_le_bytes());
            central.extend([0u8; 4]);
            central.extend(crc.to_le_bytes());
            central.extend((data.len() as u32).to_le_bytes());
            central.extend((content.len() as u32).to_le_bytes());
            central.extend((name.len() as u16).to_le_bytes());
            central.extend([0u8; 12]);
            central.extend(offset.to_le_bytes());
            central.extend(name.as_bytes());
        }
        let cd_offset = out.len() as u32;
        out.extend(&central);
        out.extend(0x0605_4b50u32.to_le_bytes());
        out.extend([0u8; 4]);
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((central.len() as u32).to_le_bytes());
        out.extend(cd_offset.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out
    }

    fn make_tpf(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut bytes = make_zip(files, Some(&TPF_PASSWORD));
        bytes.extend([0u8, 7, 0, 3, 9]); // octets parasites, longueur non multiple de 4
        unxor(&mut bytes);
        bytes
    }

    #[test]
    fn reads_encrypted_tpf_with_def() {
        let dds_a = vec![1u8; 300];
        let dds_b = b"DDS deuxieme texture".to_vec();
        let def = b"0x1A2B3C4D|C:\\Mods\\Ishimura\\a.dds\r\n0X0000FFFF|.\\b.dds\r\n0xBAD|absent.dds\r\n";
        let tpf = make_tpf(&[
            ("texmod.def", def, false),
            ("a.dds", &dds_a, true),
            ("b.dds", &dds_b, false),
        ]);

        let pack = read_bytes(tpf).unwrap();
        assert_eq!(pack.textures.len(), 2);
        assert_eq!(pack.textures[0].hash, 0x1A2B_3C4D);
        assert_eq!(pack.textures[0].data, dds_a);
        assert_eq!(pack.textures[1].hash, 0x0000_FFFF);
        assert_eq!(pack.textures[1].data, dds_b);
        assert_eq!(pack.skipped, vec!["0xBAD|absent.dds".to_owned()]);
    }

    #[test]
    fn reads_plain_zip_with_hash_in_names() {
        let zip = make_zip(
            &[("DeadSpace2_0xDEADBEEF.dds", b"abc", true), ("readme.txt", b"hi", false)],
            None,
        );
        let pack = read_bytes(zip).unwrap();
        assert_eq!(pack.textures.len(), 1);
        assert_eq!(pack.textures[0].hash, 0xDEAD_BEEF);
        assert_eq!(pack.skipped, vec!["readme.txt".to_owned()]);
    }

    #[test]
    fn rejects_garbage() {
        assert!(read_bytes(vec![0x42; 64]).is_err());
    }
}
