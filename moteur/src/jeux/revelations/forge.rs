//! Lecture des .forge d'AC1, AC2, Brotherhood et Revelations (version 25, lecture seule).
//!
//! ```text
//!   "scimitar\0", version u32 (25), position de l'en-tête u64 (0x416)
//!   en-tête : nombre u32, …, position de la 1re table u64 (+0x20)
//!   table   : nombre u32, ?, position des entrées u64 (+8), table suivante u64 (+0x10, -1 = aucune), …
//!   entrées : position u64, identifiant u32, taille u32
//!   entrée  : "FILEDATA", nom, puis deux blocs (index, objets)
//!   bloc    : 33 aa fb 57 99 fa 04 10, version u16, compression u8 (2 = LZO2A, 1 = LZO1X),
//!             taille maximale d'un morceau (2 × u16), n u16, n × (brut u16, stocké u16) (0 = 0x10000),
//!             n × (adler32 depuis 0 u32, données) ; données stockées telles quelles si brut == stocké
//!   index   : nombre u16, puis par objet (identifiant u32, taille u32, u16 ; AC1 : sans le u16) ; les objets sont collés
//!             dans le second bloc, dans le même ordre
//! ```
//! Les identifiants des objets tiennent sur 32 bits (64 dans Mirage).
use super::lzo2a;
use crate::jeux::unity::{forge::adler0, lzo};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const MAGIE: [u8; 8] = [0x33, 0xAA, 0xFB, 0x57, 0x99, 0xFA, 0x04, 0x10];

fn u16_a(b: &[u8], i: usize) -> usize { u16::from_le_bytes(b[i..i + 2].try_into().unwrap()) as usize }
fn u32_a(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64_a(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }

pub struct Entree { pub position: u64, pub identifiant: u64, pub taille: u32 }
pub struct Ressource { pub entree: usize, pub identifiant: u64, pub debut: usize, pub taille: usize }

pub struct Forge { f: File, longueur: u64, pub entrees: Vec<Entree>, pub ressources: Vec<Ressource>, cache: Option<(usize, Vec<u8>)> }

/// Index d'un paquet : (identifiant, taille) de chaque objet. 4 octets de fin tolérés.
/// AC1 : fiches de 8 octets (identifiant u32, taille u32), sans le u16 final. Le nombre étant en tête,
/// les deux formats ne se confondent pas (2 + 8n < 2 + 10n).
pub fn index(d: &[u8]) -> Option<Vec<(u64, usize)>> {
    let n = u16::from_le_bytes(d.get(..2)?.try_into().ok()?) as usize;
    if n == 0 { return None; }
    let pas = if d.len() == 2 + 8 * n { 8 } else if 2 + 10 * n <= d.len() && d.len() <= 2 + 10 * n + 4 { 10 } else { return None };
    Some((0..n).map(|k| (u32_a(d, 2 + pas * k) as u64, u32_a(d, 6 + pas * k) as usize)).collect())
}

/// Un bloc à la position `p` de `e` : ses données (au plus `limite` morceaux) et la position qui suit.
pub fn bloc(e: &[u8], p: usize, limite: usize) -> Result<(Vec<u8>, usize), String> {
    if e.get(p..p + 8) != Some(&MAGIE[..]) || p + 17 > e.len() { return Err("pas de bloc".into()); }
    let compression = e[p + 10];
    let n = u16_a(e, p + 15);
    if n == 0 || p + 17 + 4 * n > e.len() { return Err("table de bloc incohérente".into()); }
    let mut cur = p + 17 + 4 * n;
    let mut d = vec![];
    for c in 0..n {
        let br = match u16_a(e, p + 17 + 4 * c) { 0 => 0x10000, x => x };
        let st = match u16_a(e, p + 19 + 4 * c) { 0 => 0x10000, x => x };
        if c < limite {
            let x = e.get(cur + 4..cur + 4 + st).ok_or("morceau hors de l'entrée")?;
            if adler0(x) != u32_a(e, cur) { return Err("somme de contrôle fausse".into()); }
            if br == st { d.extend_from_slice(x) } else {
                match compression {
                    2 => d.extend(lzo2a::decompresser(x, br)?),
                    1 => d.extend(lzo::decompresser(x, br)?),
                    c => return Err(format!("compression {c} inconnue")),
                }
            }
        }
        cur += 4 + st;
    }
    Ok((d, cur))
}

/// Début du premier bloc d'une entrée (après « FILEDATA » et le nom).
fn debut_blocs(e: &[u8]) -> Option<usize> { e.windows(8).take(2048).position(|w| w == MAGIE) }

impl Forge {
    pub fn ouvrir(chemin: &Path) -> Result<Forge, String> {
        let mut f = File::open(chemin).map_err(|e| format!("{}: {e}", chemin.display()))?;
        let longueur = f.metadata().map_err(|e| e.to_string())?.len();
        let lire = |f: &mut File, pos: u64, n: usize| -> Result<Vec<u8>, String> {
            let mut d = vec![0u8; n];
            f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
            f.read_exact(&mut d).map_err(|e| e.to_string())?;
            Ok(d)
        };
        let tete = lire(&mut f, 0, 21)?;
        if &tete[..9] != b"scimitar\0" { return Err("pas un fichier forge".into()); }
        if u32_a(&tete, 9) != 25 { return Err(format!("forge version {} (attendu 25)", u32_a(&tete, 9))); }
        let en_tete = lire(&mut f, u64_a(&tete, 13), 0x28)?;
        let mut table = u64_a(&en_tete, 0x20);
        let mut entrees = vec![];
        let mut tours = 0;
        while table < longueur && tours < 10000 {
            tours += 1;
            let t = lire(&mut f, table, 0x18)?;
            let (n, pos) = (u32_a(&t, 0) as usize, u64_a(&t, 8));
            if pos >= longueur || n as u64 * 16 > longueur { return Err(format!("table incohérente : {pos:#x}, {n} entrées")); }
            let brut = lire(&mut f, pos, 16 * n)?;
            entrees.extend(brut.chunks_exact(16).map(|c| Entree { position: u64_a(c, 0), identifiant: u32_a(c, 8) as u64, taille: u32_a(c, 12) })
                .filter(|e| e.position < longueur));
            table = u64_a(&t, 0x10);
        }
        let mut forge = Forge { f, longueur, entrees, ressources: vec![], cache: None };
        for r in 0..forge.entrees.len() {
            let t = (forge.entrees[r].taille as usize + 2048).min(1 << 20);
            let Ok(d) = forge.lire(r, t) else { continue };
            let Some(p) = debut_blocs(&d) else { continue };
            let Ok((premier, _)) = bloc(&d, p, usize::MAX) else { continue };
            let Some(liste) = index(&premier) else { continue };
            let mut o = 0;
            for (id, n) in liste { forge.ressources.push(Ressource { entree: r, identifiant: id, debut: o, taille: n }); o += n; }
        }
        Ok(forge)
    }

    /// `n` octets depuis le début de l'entrée (moins si la fin du fichier arrive avant).
    fn lire(&mut self, rang: usize, n: usize) -> Result<Vec<u8>, String> {
        let pos = self.entrees[rang].position;
        let n = n.min((self.longueur - pos) as usize);
        let mut d = vec![0u8; n];
        self.f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        self.f.read_exact(&mut d).map_err(|e| e.to_string())?;
        Ok(d)
    }

    /// Les deux blocs décodés de l'entrée (index, objets). La taille de la table ne compte pas l'en-tête
    /// « FILEDATA » : on lit un peu au-delà, les blocs se délimitent eux-mêmes.
    pub fn blocs(&mut self, rang: usize) -> Result<(Vec<u8>, Vec<u8>), String> {
        let n = self.entrees[rang].taille as usize + 2048;
        let e = self.lire(rang, n)?;
        let p = debut_blocs(&e).ok_or("aucun bloc")?;
        let (index, suite) = bloc(&e, p, usize::MAX)?;
        let (objets, _) = bloc(&e, suite, usize::MAX)?;
        Ok((index, objets))
    }

    /// Données de l'objet au rang donné (dans la liste des ressources) ; l'entrée décodée est gardée.
    pub fn ressource(&mut self, rang: usize) -> Result<Vec<u8>, String> {
        let (e, debut, taille) = { let r = &self.ressources[rang]; (r.entree, r.debut, r.taille) };
        if self.cache.as_ref().map(|c| c.0) != Some(e) {
            let (_, objets) = self.blocs(e)?;
            self.cache = Some((e, objets));
        }
        let d = &self.cache.as_ref().unwrap().1;
        d.get(debut..debut + taille).map(|s| s.to_vec()).ok_or_else(|| "objet hors de l'entrée".into())
    }
}
