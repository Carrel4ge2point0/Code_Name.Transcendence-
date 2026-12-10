//! Réserve commune des pistes d'AC III : ressource 0x800 de DataPC_DX11.forge (« Game… », 824 438 octets).
//!
//! Un renvoi `fe` d'une animation n'est pas une valeur mais la position d'une piste dans cette réserve
//! (relevé en mémoire le 8 décembre 2026 : adresse de la piste = réserve + 0xF + valeur). Les pistes y ont
//! la forme qu'elles ont en mémoire, sans les champs taille et nombre du fichier :
//!
//! ```text
//!   ressource : type u32, ? u32, longueur du nom u32, nom, 0x1b octets dont la taille u32 des pistes (en dernier), pistes
//!   piste     : codec u8, n u8 (ou longueur du masque avec ses bits hauts), temps, bourrage jusqu'à l'unité, clés
//!   entre deux pistes, parfois un octet de bourrage (0 ou ff)
//! ```
//! Sert à savoir ce que désigne un renvoi : seuls ceux qui désignent une rotation peuvent être convertis.
use super::forge::Forge;
use crate::jeux::mirage::anim::family;
use crate::Res;
use std::collections::HashMap;
use std::path::Path;

pub const FORGE: &str = "DataPC_DX11.forge";
pub const IDENTIFIANT: u64 = 0x800;

fn u32_a(b: &[u8], i: usize) -> Option<usize> { Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize) }

/// Valeur d'un renvoi `fe` -> codec de base de la piste qu'il désigne.
pub fn familles_ressource(r: &[u8]) -> Res<HashMap<u32, u8>> {
    let nom = u32_a(r, 8).ok_or("réserve trop courte")?;
    let debut = 12 + nom + 0x1f;
    let taille = u32_a(r, debut - 4).ok_or("réserve trop courte")?;
    if debut + taille > r.len() || taille < 16 { return Err(format!("réserve incohérente (pistes à {debut:#x}, {taille} octets)")); }
    let p_ = &r[debut..debut + taille];
    let mut f = HashMap::new();
    let mut p = 0usize;
    while p + 2 <= p_.len() {
        let t = p_[p];
        let Some((base, k, mode)) = family(t) else {
            if (t == 0 || t == 0xff) && p_.get(p + 1).is_some_and(|x| family(*x).is_some()) { p += 1; continue; }
            break;
        };
        let u = if matches!(base, 78 | 66) { 8 } else { match k { 4 | 8 | 12 => 4, 2 | 6 => 2, _ => 1 } };
        let b1 = p_[p + 1] as usize;
        if mode != 2 && b1 == 0 { break; }
        let (n, entete) = if mode == 2 {
            let l = b1 & 63;
            let n: u32 = p_.get(p + 2..p + 2 + l).ok_or("masque hors de la réserve")?.iter().map(|x| x.count_ones()).sum();
            (n as usize, (l + 2 + u - 1) / u * u)
        } else if b1 == 1 { (1, u.max(2)) } else if mode == 0 { (b1, (b1 - 1 + 2 + u - 1) / u * u) } else { (b1, (2 * (b1 - 1) + 2 + u - 1) / u * u) };
        if n == 0 { break; }
        f.insert((p + 1) as u32, base);
        p += entete + k * n;
    }
    if f.len() < 1000 { return Err(format!("réserve : seulement {} pistes lues", f.len())); }
    Ok(f)
}

/// Lit la réserve dans le dossier du jeu.
pub fn familles(dossier: &Path) -> Res<HashMap<u32, u8>> {
    let mut forge = Forge::ouvrir(&dossier.join(FORGE))?;
    let rang = forge.ressources.iter().position(|r| r.identifiant == IDENTIFIANT).ok_or("réserve des pistes absente de DataPC_DX11.forge")?;
    familles_ressource(&forge.ressource(rang)?)
}
