//! Lecture des .forge d'Unity (lecture seule). Même en-tête et même table d'entrées que Mirage ;
//! les blocs diffèrent :
//!
//! ```text
//!   33 aa fb 57 99 fa 04 10   magie
//!   01 00  01  00 80 00 80    version, compression (1 = LZO1X), taille maximale d'un morceau (0x8000)
//!   n: u32                    nombre de morceaux
//!   n × (brut: u16, stocké: u16)          0 veut dire 0x10000
//!   n × (adler32 depuis 0: u32, données)  données stockées telles quelles si brut == stocké
//! ```
use super::lzo;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const MAGIE: [u8; 8] = [0x33, 0xAA, 0xFB, 0x57, 0x99, 0xFA, 0x04, 0x10];

fn u16_a(b: &[u8], i: usize) -> usize { u16::from_le_bytes(b[i..i + 2].try_into().unwrap()) as usize }
fn u32_a(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64_a(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }

pub struct Entree { pub position: u64, pub identifiant: u64, pub taille: u32, pub rang_table: usize }

/// Une ressource : une entrée de la table peut en regrouper plusieurs (fiche du premier bloc :
/// nombre u16, puis par ressource identifiant u64, taille u32, drapeaux u16 ; les données suivent,
/// collées dans le second bloc, dans le même ordre).
pub struct Ressource { pub entree: usize, pub identifiant: u64, pub debut: usize, pub taille: usize }

pub struct Forge { f: File, pub entrees: Vec<Entree>, pub ressources: Vec<Ressource>, cache: Option<(usize, Vec<u8>)>, meta: u64 }

/// Fiche d'une entrée : (identifiant, taille) de chaque ressource.
pub fn fiche(d: &[u8]) -> Option<Vec<(u64, usize)>> {
    let n = u16::from_le_bytes(d.get(..2)?.try_into().ok()?) as usize;
    if 2 + 14 * n != d.len() { return None; }
    Some((0..n).map(|k| (u64_a(d, 2 + 14 * k), u32_a(d, 10 + 14 * k) as usize)).collect())
}

/// Adler-32 partant de 0, comme Mirage.
pub fn adler0(d: &[u8]) -> u32 {
    let (mut a, mut b) = (0u32, 0u32);
    for x in d { a = (a + *x as u32) % 65521; b = (b + a) % 65521; }
    (b << 16) | a
}

/// Données de chaque bloc d'une entrée (déjà lue en mémoire). `limite` : morceaux décompressés au plus par bloc.
pub fn blocs(e: &[u8], limite: usize) -> Result<Vec<Vec<u8>>, String> {
    let (mut p, mut sortie) = (0usize, vec![]);
    while p + 19 <= e.len() && e[p..p + 8] == MAGIE {
        let n = u32_a(e, p + 15) as usize;
        if n == 0 || p + 19 + 4 * n > e.len() { return Err("table de bloc incohérente".into()); }
        let mut cur = p + 19 + 4 * n;
        let mut d = vec![];
        for c in 0..n {
            let br = match u16_a(e, p + 19 + 4 * c) { 0 => 0x10000, x => x };
            let st = match u16_a(e, p + 21 + 4 * c) { 0 => 0x10000, x => x };
            if c < limite {
                let x = e.get(cur + 4..cur + 4 + st).ok_or("morceau hors de l'entrée")?;
                if adler0(x) != u32_a(e, cur) { return Err("somme de contrôle fausse".into()); }
                if br == st { d.extend_from_slice(x) } else { d.extend(lzo::decompresser(x, br)?) }
            }
            cur += 4 + st;
        }
        p = cur;
        sortie.push(d);
    }
    if sortie.is_empty() { Err("aucun bloc".into()) } else { Ok(sortie) }
}

impl Forge {
    pub fn ouvrir(chemin: &Path) -> Result<Forge, String> {
        let mut f = File::open(chemin).map_err(|e| format!("{}: {e}", chemin.display()))?;
        let taille = f.metadata().map_err(|e| e.to_string())?.len();
        let mut tete = vec![0u8; 0x476];
        f.read_exact(&mut tete).map_err(|e| e.to_string())?;
        if &tete[..9] != b"scimitar\0" { return Err("pas un fichier forge".into()); }
        let debut = u64_a(&tete, 13) as usize;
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
            // Le premier bloc (la fiche) est au début de l'entrée : 1 Mo suffit largement.
            let t = (forge.entrees[r].taille as usize).min(1 << 20);
            let Ok(d) = forge.lire(r, t) else { continue };
            let Ok(premier) = premier_bloc(&d) else { continue };
            let Some(liste) = fiche(&premier) else { continue };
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

    /// Fiche de 192 octets de l'entrée dans la table des métadonnées (taille, type, nom…).
    pub fn fiche_meta(&mut self, rang: usize) -> Result<Vec<u8>, String> {
        let mut d = vec![0u8; 192];
        self.f.seek(SeekFrom::Start(self.meta + 192 * self.entrees[rang].rang_table as u64)).map_err(|e| e.to_string())?;
        self.f.read_exact(&mut d).map_err(|e| e.to_string())?;
        Ok(d)
    }

    /// Octets bruts de l'entrée (blocs compris).
    pub fn brut(&mut self, rang: usize) -> Result<Vec<u8>, String> { let n = self.entrees[rang].taille as usize; self.lire(rang, n) }

    /// Données de la ressource au rang donné (dans la liste des ressources). L'entrée décompressée
    /// est gardée : les ressources voisines se lisent sans tout redécompresser.
    pub fn ressource(&mut self, rang: usize) -> Result<Vec<u8>, String> {
        let (e, debut, taille) = { let r = &self.ressources[rang]; (r.entree, r.debut, r.taille) };
        if self.cache.as_ref().map(|c| c.0) != Some(e) {
            let b = blocs(&self.brut(e)?, usize::MAX)?;
            let donnees = b.into_iter().nth(1).ok_or("entrée sans données")?;
            self.cache = Some((e, donnees));
        }
        let d = &self.cache.as_ref().unwrap().1;
        d.get(debut..debut + taille).map(|s| s.to_vec()).ok_or_else(|| "ressource hors de l'entrée".into())
    }
}

/// Seulement le premier bloc d'une entrée (qui peut être tronquée après lui).
fn premier_bloc(e: &[u8]) -> Result<Vec<u8>, String> {
    if e.len() < 19 || e[..8] != MAGIE { return Err("pas de bloc".into()); }
    let n = u32_a(e, 15) as usize;
    if n == 0 || 19 + 4 * n > e.len() { return Err("table de bloc incohérente".into()); }
    let mut cur = 19 + 4 * n;
    let mut d = vec![];
    for c in 0..n {
        let br = match u16_a(e, 19 + 4 * c) { 0 => 0x10000, x => x };
        let st = match u16_a(e, 21 + 4 * c) { 0 => 0x10000, x => x };
        let x = e.get(cur + 4..cur + 4 + st).ok_or("fiche tronquée")?;
        if br == st { d.extend_from_slice(x) } else { d.extend(lzo::decompresser(x, br)?) }
        cur += 4 + st;
    }
    Ok(d)
}
