//! Lecture des .forge d'AC III Remastered (version 27, lecture seule). Mélange des deux familles déjà lues :
//!
//! ```text
//!   "scimitar\0", version u32 (27), position de l'en-tête u64 (0x41a)
//!   en-tête : nombre u32 (+0), position des entrées u64 (+0x34), position des métadonnées u64 (+0x4c)  (comme Unity)
//!   entrées : position u64, identifiant u64, taille u32 (20 octets)                                    (comme Unity)
//!   entrée  : un préfixe de longueur variable (8 octets le plus souvent), puis deux blocs (index, objets)
//!   bloc    : magie, version u16 (1), compression u8 (0 = LZO1X), 00 80 00 80, n u16,
//!             n × (brut u16, stocké u16) (0 = 0x10000), n × (adler32 depuis 0, données)              (comme Revelations)
//!   index   : nombre u16, puis par objet identifiant u64, taille u32, u16                             (comme Unity)
//! ```
use crate::jeux::unity::{forge::adler0, lzo};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const MAGIE: [u8; 8] = [0x33, 0xAA, 0xFB, 0x57, 0x99, 0xFA, 0x04, 0x10];

fn u16_a(b: &[u8], i: usize) -> usize { u16::from_le_bytes(b[i..i + 2].try_into().unwrap()) as usize }
fn u32_a(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64_a(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }

pub struct Entree { pub position: u64, pub identifiant: u64, pub taille: u32, pub rang_table: usize }
pub struct Ressource { pub entree: usize, pub identifiant: u64, pub debut: usize, pub taille: usize }

pub struct Forge { f: File, pub entrees: Vec<Entree>, pub ressources: Vec<Ressource>, cache: Option<(usize, Vec<u8>)>, pub meta: u64 }

/// Index d'une entrée : (identifiant, taille) de chaque objet.
pub fn index(d: &[u8]) -> Option<Vec<(u64, usize)>> {
    let n = u16::from_le_bytes(d.get(..2)?.try_into().ok()?) as usize;
    if n == 0 || 2 + 14 * n != d.len() { return None; }
    Some((0..n).map(|k| (u64_a(d, 2 + 14 * k), u32_a(d, 10 + 14 * k) as usize)).collect())
}

/// Un bloc à la position `p` de `e` : ses données (au plus `limite` morceaux décodés) et la position qui suit.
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
                    0 => d.extend(lzo::decompresser(x, br)?),
                    c => return Err(format!("compression {c} inconnue")),
                }
            }
        }
        cur += 4 + st;
    }
    Ok((d, cur))
}

/// Début du premier bloc d'une entrée (après le préfixe).
pub fn debut_blocs(e: &[u8]) -> Option<usize> { e.windows(8).take(4096).position(|w| w == MAGIE) }

impl Forge {
    pub fn ouvrir(chemin: &Path) -> Result<Forge, String> {
        let mut f = File::open(chemin).map_err(|e| format!("{}: {e}", chemin.display()))?;
        let taille = f.metadata().map_err(|e| e.to_string())?.len();
        let mut tete = vec![0u8; 0x41a + 0x60];
        f.read_exact(&mut tete).map_err(|e| e.to_string())?;
        if &tete[..9] != b"scimitar\0" { return Err("pas un fichier forge".into()); }
        if u32_a(&tete, 9) != 27 { return Err(format!("forge version {} (attendu 27)", u32_a(&tete, 9))); }
        let debut = u64_a(&tete, 13) as usize;
        if debut + 0x54 > tete.len() { return Err("en-tête inattendu".into()); }
        let nombre = u32_a(&tete, debut) as usize;
        let pos = u64_a(&tete, debut + 0x34);
        if pos >= taille || nombre as u64 * 20 > taille { return Err(format!("table incohérente : {pos:#x}, {nombre} entrées")); }
        let mut brut = vec![0u8; nombre * 20];
        f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
        f.read_exact(&mut brut).map_err(|e| e.to_string())?;
        let entrees: Vec<Entree> = brut.chunks_exact(20).enumerate()
            .map(|(k, c)| Entree { position: u64_a(c, 0), identifiant: u64_a(c, 8), taille: u32_a(c, 16), rang_table: k })
            .filter(|e| e.position + e.taille as u64 <= taille).collect();
        let meta = u64_a(&tete, debut + 0x4c);
        let mut forge = Forge { f, entrees, ressources: vec![], cache: None, meta };
        for r in 0..forge.entrees.len() {
            let t = (forge.entrees[r].taille as usize).min(1 << 20);
            let Ok(d) = forge.lire(r, t) else { continue };
            let Some(p) = debut_blocs(&d) else { continue };
            let Ok((premier, _)) = bloc(&d, p, usize::MAX) else { continue };
            let Some(liste) = index(&premier) else { continue };
            let mut o = 0;
            for (id, n) in liste { forge.ressources.push(Ressource { entree: r, identifiant: id, debut: o, taille: n }); o += n; }
        }
        Ok(forge)
    }

    fn lire(&mut self, rang: usize, n: usize) -> Result<Vec<u8>, String> {
        let mut d = vec![0u8; n];
        self.f.seek(SeekFrom::Start(self.entrees[rang].position)).map_err(|e| e.to_string())?;
        self.f.read_exact(&mut d).map_err(|e| e.to_string())?;
        Ok(d)
    }

    /// Octets bruts de l'entrée (préfixe et blocs).
    pub fn brut(&mut self, rang: usize) -> Result<Vec<u8>, String> { let n = self.entrees[rang].taille as usize; self.lire(rang, n) }

    /// Les deux blocs décodés de l'entrée (index, objets).
    pub fn blocs(&mut self, rang: usize) -> Result<(Vec<u8>, Vec<u8>), String> {
        let e = self.brut(rang)?;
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
