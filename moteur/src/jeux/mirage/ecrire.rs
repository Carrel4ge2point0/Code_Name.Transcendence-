//! Écriture d'un petit .forge de remplacement (`DataPC_extra_patch_02.forge`), d'après
//! `ecrire_forge.py` de Puppet Killer (essais validés en jeu le 12 novembre 2026).
//!
//! - en-tête « scimitar » de 0x41a octets repris d'un .forge officiel (DataPC_extra_DX12) ;
//! - descripteurs à 0x41a et 0x446, table d'entrées à 0x476 (position u64, identifiant u64, taille u32) ;
//! - une animation = deux blocs : fiche de 16 octets (01 00, identifiant, taille, 00 00) puis la ressource ;
//!   chaque bloc est stocké sans compression, par morceaux de 256 Ko au plus, avec une somme Adler-32 partant de 0 ;
//! - entrées de service (0x91, 0x10) recopiées telles quelles depuis le .forge officiel ;
//! - fichier complété par des zéros jusqu'à un multiple de 0x8000.

pub const MAGIE: [u8; 8] = [0x33, 0xaa, 0xfb, 0x57, 0x99, 0xfa, 0x04, 0x10];
const ENTETE_BLOC: [u8; 7] = [0x03, 0x00, 0x08, 0x00, 0x00, 0x04, 0x80];
const TABLE: usize = 0x41a;
const DESC2: usize = 0x446;
const ENTREES: usize = 0x476;
const MORCEAU: usize = 0x40000;

type Res<T> = Result<T, String>;

fn u32_a(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64_a(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }

/// Adler-32 partant de 0 (comme `zlib.adler32(d, 0)`), ce que le jeu attend.
pub fn adler0(d: &[u8]) -> u32 {
    let (mut a, mut b) = (0u32, 0u32);
    for x in d { a = (a + *x as u32) % 65521; b = (b + a) % 65521; }
    (b << 16) | a
}

fn bloc_stocke(d: &[u8]) -> Vec<u8> {
    let morceaux: Vec<&[u8]> = if d.is_empty() { vec![d] } else { d.chunks(MORCEAU).collect() };
    let mut s = MAGIE.to_vec();
    s.extend_from_slice(&ENTETE_BLOC);
    s.extend_from_slice(&(morceaux.len() as u32).to_le_bytes());
    for m in &morceaux { for _ in 0..2 { s.extend_from_slice(&(m.len() as u32).to_le_bytes()); } }
    for m in &morceaux { s.extend_from_slice(&adler0(m).to_le_bytes()); s.extend_from_slice(m); }
    s
}

fn entree_animation(id: u64, ressource: &[u8]) -> Vec<u8> {
    let mut fiche = 1u16.to_le_bytes().to_vec();
    fiche.extend_from_slice(&id.to_le_bytes());
    fiche.extend_from_slice(&(ressource.len() as u32).to_le_bytes());
    fiche.extend_from_slice(&[0, 0]);
    let mut e = bloc_stocke(&fiche);
    e.extend(bloc_stocke(ressource));
    e
}

/// Entrées d'un .forge à table simple : (identifiant, octets bruts de l'entrée).
pub fn entrees(b: &[u8]) -> Res<Vec<(u64, Vec<u8>)>> {
    if b.len() < ENTREES || &b[..9] != b"scimitar\0" { return Err("pas un .forge".into()); }
    let n = u32_a(b, TABLE) as usize;
    let table = u64_a(b, TABLE + 0x34) as usize;
    (0..n).map(|k| {
        let o = table + 20 * k;
        let (p, id, t) = (u64_a(b, o) as usize, u64_a(b, o + 8), u32_a(b, o + 16) as usize);
        b.get(p..p + t).map(|d| (id, d.to_vec())).ok_or_else(|| format!("entrée {id:#x} hors du fichier"))
    }).collect()
}

/// Fabrique le .forge : `modele` = .forge officiel (en-tête et entrées de service 0x91, 0x10).
pub fn fabriquer(modele: &[u8], anims: &[(u64, Vec<u8>)]) -> Res<Vec<u8>> {
    if modele.len() < ENTREES || &modele[..9] != b"scimitar\0" || u64_a(modele, 13) != TABLE as u64 {
        return Err("modèle de .forge inattendu".into());
    }
    // Ordre des fichiers officiels : ressources, 0x91, puis 0x10.
    let tous = entrees(modele)?;
    let services: Vec<(u64, Vec<u8>)> = [0x91u64, 0x10].iter().filter_map(|s| tous.iter().find(|(i, _)| i == s).cloned()).collect();
    if services.len() != 2 { return Err("entrées de service 0x91 et 0x10 absentes du modèle".into()); }
    let mut contenus: Vec<(u64, Vec<u8>)> = anims.iter().map(|(i, r)| (*i, entree_animation(*i, r))).collect();
    contenus.extend(services);
    let n = contenus.len();
    let capacite = n + 6;
    let debut = ENTREES + 20 * capacite + 1;
    let mut s = modele[..TABLE].to_vec();
    s.extend_from_slice(&(n as u32).to_le_bytes());
    s.extend_from_slice(&[0; 12]); s.extend_from_slice(&[0xff; 12]);
    s.extend_from_slice(&(capacite as u32).to_le_bytes()); s.extend_from_slice(&1u32.to_le_bytes());
    s.extend_from_slice(&(DESC2 as u64).to_le_bytes());
    s.extend_from_slice(&(n as u64).to_le_bytes()); s.extend_from_slice(&(ENTREES as u64).to_le_bytes());
    s.extend_from_slice(&[0xff; 8]);
    s.extend_from_slice(&0u32.to_le_bytes()); s.extend_from_slice(&((capacite - 1) as u32).to_le_bytes());
    s.extend_from_slice(&[0xff; 16]);
    debug_assert_eq!(s.len(), ENTREES);
    let mut pos = debut;
    for (id, c) in &contenus {
        s.extend_from_slice(&(pos as u64).to_le_bytes()); s.extend_from_slice(&id.to_le_bytes());
        s.extend_from_slice(&(c.len() as u32).to_le_bytes());
        pos += c.len();
    }
    s.resize(debut, 0);
    for (_, c) in &contenus { s.extend_from_slice(c); }
    s.resize(s.len().div_ceil(0x8000) * 0x8000, 0);
    Ok(s)
}

/// Relecture indépendante : données du dernier bloc de l'entrée `id` (sommes vérifiées).
pub fn relire(b: &[u8], id: u64) -> Res<Vec<u8>> {
    let (_, e) = entrees(b)?.into_iter().find(|(i, _)| *i == id).ok_or("identifiant absent")?;
    let (mut p, mut dernier) = (0usize, None);
    while p + 19 <= e.len() && e[p..p + 8] == MAGIE {
        let m = u32_a(&e, p + 15) as usize;
        let mut cur = p + 19 + 8 * m;
        let mut d = vec![];
        for c in 0..m {
            let (br, co) = (u32_a(&e, p + 19 + 8 * c) as usize, u32_a(&e, p + 23 + 8 * c) as usize);
            let morceau = e.get(cur + 4..cur + 4 + co).ok_or("morceau tronqué")?;
            if br != co || adler0(morceau) != u32_a(&e, cur) { return Err(format!("morceau invalide dans {id:#x}")); }
            d.extend_from_slice(morceau);
            cur += 4 + co;
        }
        p = cur;
        dernier = Some(d);
    }
    dernier.ok_or_else(|| "aucun bloc".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adler() { assert_eq!(adler0(b"Wikipedia"), 0x11E60398 - 1 - (9 << 16)); }
    #[test]
    fn gros_bloc() {
        let d: Vec<u8> = (0..600_000u32).map(|i| (i * 7) as u8).collect();
        let b = bloc_stocke(&d);
        assert_eq!(u32_a(&b, 15), 3);
    }
}
