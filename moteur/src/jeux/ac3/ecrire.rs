//! Sortie d'AC III Remastered : réécriture d'un .forge version 27, même méthode que pour la génération AC2
//! (revelations/ecrire.rs). Chaque entrée (paquet) qui contient une des animations est reconstruite,
//! ajoutée en fin de fichier, et la table pointe dessus. L'ancienne place reste dans le fichier, inutilisée.
//!
//! ```text
//!   table  : entrées de 20 octets (position u64, identifiant u64, taille u32) à en-tête+0x34,
//!            fiches de métadonnées de 192 octets (taille u32 en tête) à en-tête+0x4c
//!   entrée : préfixe gardé tel quel (8 octets dans DataPC_DX11.forge), deux blocs (index, objets) ;
//!            taille déclarée = longueur exacte de l'entrée
//!   bloc   : magie, 01 00, 00 (LZO1X), 00 80 00 80, n u16, n × (brut u16, stocké u16), n × (adler32, données)
//!   index  : nombre u16, puis 14 octets par objet (identifiant u64, taille u32, u16)
//! ```
//!
//! Les morceaux sont recompressés en LZO1X : Unity plante quand une entrée grossit trop, mieux vaut garder
//! une taille voisine de l'originale.
use super::forge::{bloc, debut_blocs, index, MAGIE};
use crate::jeux::unity::{forge::adler0, lzo};
use std::collections::HashMap;

const MORCEAU: usize = 0x8000;
const FICHE: usize = 192;

fn u32_a(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64_a(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }
fn pose32(b: &mut [u8], i: usize, v: u32) { b[i..i + 4].copy_from_slice(&v.to_le_bytes()); }
fn pose64(b: &mut [u8], i: usize, v: u64) { b[i..i + 8].copy_from_slice(&v.to_le_bytes()); }

struct Ligne { ligne: usize, fiche: usize, position: usize, identifiant: u64, taille: usize }

fn lignes(f: &[u8]) -> Result<Vec<Ligne>, String> {
    if f.len() < 0x41a + 0x60 || &f[..9] != b"scimitar\0" || u32_a(f, 9) != 27 { return Err("pas un forge version 27".into()); }
    let tete = u64_a(f, 13) as usize;
    let n = u32_a(f, tete) as usize;
    let (pos, meta) = (u64_a(f, tete + 0x34) as usize, u64_a(f, tete + 0x4c) as usize);
    if pos + 20 * n > f.len() || meta + FICHE * n > f.len() { return Err("table incohérente".into()); }
    Ok((0..n).map(|k| {
        let l = pos + 20 * k;
        Ligne { ligne: l, fiche: meta + FICHE * k, position: u64_a(f, l) as usize, identifiant: u64_a(f, l + 8), taille: u32_a(f, l + 16) as usize }
    }).collect())
}

/// Écrit un bloc en morceaux LZO1X (stockés tels quels quand la compression ne gagne rien), relus un à un.
fn ecrire_bloc(d: &[u8]) -> Result<Vec<u8>, String> {
    let morceaux: Vec<(usize, Vec<u8>)> = d.chunks(MORCEAU).map(|c| {
        let z = lzo::compresser(c);
        if z.len() >= c.len() { return Ok((c.len(), c.to_vec())); }
        if lzo::decompresser(&z, c.len())? != c { return Err("compression LZO : relecture différente".to_string()); }
        Ok((c.len(), z))
    }).collect::<Result<_, String>>()?;
    if morceaux.is_empty() || morceaux.len() > 0xffff { return Err("bloc vide ou trop grand".into()); }
    let mut s = MAGIE.to_vec();
    s.extend_from_slice(&[0x01, 0x00, 0x00, 0x00, 0x80, 0x00, 0x80]);
    s.extend_from_slice(&(morceaux.len() as u16).to_le_bytes());
    for (br, z) in &morceaux {
        s.extend_from_slice(&((br & 0xffff) as u16).to_le_bytes());
        s.extend_from_slice(&((z.len() & 0xffff) as u16).to_le_bytes());
    }
    for (_, z) in &morceaux { s.extend_from_slice(&adler0(z).to_le_bytes()); s.extend_from_slice(z); }
    Ok(s)
}

/// Reconstruit une entrée en remplaçant les objets demandés, ou `None` si elle n'en contient aucun.
fn reconstruire(e: &[u8], anims: &HashMap<u64, &Vec<u8>>) -> Result<Option<(Vec<u8>, Vec<u64>)>, String> {
    let Some(p) = debut_blocs(e) else { return Ok(None) };
    let Ok((idx, suite)) = bloc(e, p, usize::MAX) else { return Ok(None) };
    let Some(liste) = index(&idx) else { return Ok(None) };
    if !liste.iter().any(|(id, _)| anims.contains_key(id)) { return Ok(None); }
    let (objets, fin) = bloc(e, suite, usize::MAX)?;
    if fin != e.len() { return Err(format!("entrée : fin des blocs {fin} au lieu de {}", e.len())); }
    if liste.iter().map(|(_, n)| n).sum::<usize>() != objets.len() { return Err("objets de taille inattendue".into()); }
    let mut nidx = idx.clone();
    let mut nobj = Vec::with_capacity(objets.len());
    let (mut o, mut faits) = (0, vec![]);
    for (k, (id, n)) in liste.iter().enumerate() {
        match anims.get(id) {
            Some(b) => { nobj.extend_from_slice(b); pose32(&mut nidx, 10 + 14 * k, b.len() as u32); faits.push(*id); }
            None => nobj.extend_from_slice(&objets[o..o + n]),
        }
        o += n;
    }
    let mut n = e[..p].to_vec();
    n.extend(ecrire_bloc(&nidx)?);
    n.extend(ecrire_bloc(&nobj)?);
    Ok(Some((n, faits)))
}

/// Remplace les animations dans un forge entier. Renvoie le nouveau fichier et les identifiants remplacés
/// (une fois par entrée qui les contenait).
pub fn remplacer(origine: &[u8], anims: &[(u64, Vec<u8>)]) -> Result<(Vec<u8>, Vec<u64>), String> {
    let voulues: HashMap<u64, &Vec<u8>> = anims.iter().map(|(i, b)| (*i, b)).collect();
    let mut f = origine.to_vec();
    let mut faits = vec![];
    for l in lignes(origine)? {
        if l.taille == 0 || l.position + l.taille > origine.len() { continue; }
        let Some((n, ids)) = reconstruire(&origine[l.position..l.position + l.taille], &voulues)
            .map_err(|e| format!("entrée {:#x} : {e}", l.identifiant))? else { continue };
        if n.len() > u32::MAX as usize { return Err("entrée trop grande".into()); }
        while f.len() % 16 != 0 { f.push(0); }
        let pos = f.len();
        f.extend_from_slice(&n);
        pose64(&mut f, l.ligne, pos as u64);
        pose32(&mut f, l.ligne + 16, n.len() as u32);
        pose32(&mut f, l.fiche, n.len() as u32);
        println!("  entrée {:#x} : {} animation(s), {} -> {} octets", l.identifiant, ids.len(), l.taille, n.len());
        faits.extend(ids);
    }
    if !faits.is_empty() { relire(&f, &voulues)?; }
    Ok((f, faits))
}

/// Relecture indépendante : chaque entrée qui contient une des animations doit la rendre à l'identique.
fn relire(f: &[u8], voulues: &HashMap<u64, &Vec<u8>>) -> Result<(), String> {
    for l in lignes(f)? {
        if l.taille == 0 || l.position + l.taille > f.len() { continue; }
        let e = &f[l.position..l.position + l.taille];
        let Some(p) = debut_blocs(e) else { continue };
        let Ok((idx, suite)) = bloc(e, p, usize::MAX) else { continue };
        let Some(liste) = index(&idx) else { continue };
        if !liste.iter().any(|(id, _)| voulues.contains_key(id)) { continue; }
        let (objets, fin) = bloc(e, suite, usize::MAX)?;
        if fin != e.len() { return Err(format!("relecture : entrée {:#x} de longueur incohérente", l.identifiant)); }
        let mut o = 0;
        for (id, n) in liste {
            if let Some(b) = voulues.get(&id) {
                if objets.get(o..o + n) != Some(&b[..]) { return Err(format!("relecture : {id:#x} différente dans l'entrée {:#x}", l.identifiant)); }
            }
            o += n;
        }
    }
    Ok(())
}
