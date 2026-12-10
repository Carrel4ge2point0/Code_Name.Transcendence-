//! Sortie de la génération AC2 (Brotherhood) et d'AC1 : réécriture d'un .forge version 25, même méthode que pour
//! Origins et Valhalla (mirage/paquet.rs). Chaque entrée (paquet) qui contient une des animations est
//! reconstruite en blocs stockés (non compressés), ajoutée en fin de fichier, et la table pointe dessus.
//! L'ancienne place reste dans le fichier, inutilisée.
//!
//! Brotherhood range une copie des animations d'Ezio dans le paquet de chaque tenue (Ezio_Civil,
//! Ezio_Rome, armures…) : toutes les entrées qui contiennent l'animation sont réécrites.
//!
//! ```text
//!   table (forge.rs) : …, +0x20 position de la table des métadonnées (une fiche de 188 octets par entrée,
//!                      taille u32 en tête)
//!   entrée : en-tête « FILEDATA » de 444 octets (nom, puis identifiant u32 et taille u32), deux blocs ;
//!            taille (table, en-tête, fiche) = longueur de l'entrée − 440
//!   bloc   : magie, 01 00, 02, 00 80 00 80, n u16, n × (brut u16, stocké u16), n × (adler32, données) ;
//!            un morceau stocké tel quel a brut == stocké (82 morceaux sur 120 déjà ainsi dans les index)
//! ```
use super::forge::{bloc, index, MAGIE};
use crate::jeux::unity::forge::adler0;
use std::collections::HashMap;

const MORCEAU: usize = 0x8000;
const FICHE: usize = 188;
/// Longueur de l'entrée moins sa taille déclarée (vérifié sur 113 des 115 entrées de DataPC.forge).
const ECART: usize = 440;

fn u32_a(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64_a(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }
fn pose32(b: &mut [u8], i: usize, v: u32) { b[i..i + 4].copy_from_slice(&v.to_le_bytes()); }
fn pose64(b: &mut [u8], i: usize, v: u64) { b[i..i + 8].copy_from_slice(&v.to_le_bytes()); }

/// Une entrée de la table : où est sa ligne (position, identifiant, taille) et sa fiche de métadonnées.
struct Ligne { ligne: usize, fiche: usize, position: usize, identifiant: u32, taille: u32 }

fn lignes(f: &[u8]) -> Result<Vec<Ligne>, String> {
    if f.len() < 0x416 + 0x28 || &f[..9] != b"scimitar\0" || u32_a(f, 9) != 25 { return Err("pas un forge version 25".into()); }
    let en_tete = u64_a(f, 13) as usize;
    let mut table = u64_a(f, en_tete + 0x20) as usize;
    let mut v = vec![];
    let mut tours = 0;
    while table < f.len() && table + 0x30 <= f.len() && tours < 10000 {
        tours += 1;
        let n = u32_a(f, table) as usize;
        let (pos, meta) = (u64_a(f, table + 8) as usize, u64_a(f, table + 0x20) as usize);
        if pos + 16 * n > f.len() || meta + FICHE * n > f.len() { return Err("table incohérente".into()); }
        for k in 0..n {
            let l = pos + 16 * k;
            v.push(Ligne { ligne: l, fiche: meta + FICHE * k, position: u64_a(f, l) as usize, identifiant: u32_a(f, l + 8), taille: u32_a(f, l + 12) });
        }
        table = usize::try_from(u64_a(f, table + 0x10)).unwrap_or(usize::MAX);
    }
    Ok(v)
}

/// Écrit un bloc en morceaux stockés.
fn ecrire_bloc(d: &[u8], compression: u8) -> Vec<u8> {
    let morceaux: Vec<&[u8]> = if d.is_empty() { vec![&d[..0]] } else { d.chunks(MORCEAU).collect() };
    let mut s = MAGIE.to_vec();
    s.extend_from_slice(&[0x01, 0x00, compression, 0x00, 0x80, 0x00, 0x80]);
    s.extend_from_slice(&(morceaux.len() as u16).to_le_bytes());
    for m in &morceaux {
        let t = (m.len() & 0xffff) as u16;
        s.extend_from_slice(&t.to_le_bytes());
        s.extend_from_slice(&t.to_le_bytes());
    }
    for m in &morceaux { s.extend_from_slice(&adler0(m).to_le_bytes()); s.extend_from_slice(m); }
    s
}

/// Début du premier bloc d'une entrée.
fn debut_blocs(e: &[u8]) -> Option<usize> { e.windows(8).take(2048).position(|w| w == MAGIE) }

/// Reconstruit une entrée en remplaçant les objets demandés. Renvoie la nouvelle entrée et les
/// identifiants remplacés, ou `None` si l'entrée n'en contient aucun.
fn reconstruire(e: &[u8], l: &Ligne, anims: &HashMap<u64, &Vec<u8>>) -> Result<Option<(Vec<u8>, Vec<u64>)>, String> {
    let Some(p) = debut_blocs(e) else { return Ok(None) };
    let Ok((idx, suite)) = bloc(e, p, usize::MAX) else { return Ok(None) };
    let Some(liste) = index(&idx) else { return Ok(None) };
    if !liste.iter().any(|(id, _)| anims.contains_key(id)) { return Ok(None); }
    let (objets, fin) = bloc(e, suite, usize::MAX)?;
    if fin != l.taille as usize + ECART { return Err(format!("entrée {:#x} : longueur {fin} inattendue (taille {})", l.identifiant, l.taille)); }
    if liste.iter().map(|(_, n)| n).sum::<usize>() != objets.len() { return Err(format!("entrée {:#x} : objets de taille inattendue", l.identifiant)); }
    // Fiches d'index : 10 octets (AC2), 8 (AC1).
    let pas = if idx.len() == 2 + 8 * liste.len() { 8 } else { 10 };
    let mut nidx = idx.clone();
    let mut nobj = Vec::with_capacity(objets.len());
    let (mut o, mut faits) = (0, vec![]);
    for (k, (id, n)) in liste.iter().enumerate() {
        match anims.get(id) {
            Some(b) => { nobj.extend_from_slice(b); pose32(&mut nidx, 6 + pas * k, b.len() as u32); faits.push(*id); }
            None => nobj.extend_from_slice(&objets[o..o + n]),
        }
        o += n;
    }
    let mut tete = e[..p].to_vec();
    // identifiant et taille dans l'en-tête FILEDATA
    let t = (8..p.saturating_sub(8)).find(|&i| u32_a(&tete, i) == l.identifiant && u32_a(&tete, i + 4) == l.taille)
        .ok_or_else(|| format!("entrée {:#x} : taille absente de l'en-tête", l.identifiant))?;
    let mut n = tete.clone();
    // Même code de compression que l'original (2 = LZO2A dans AC2, 1 = LZO1X dans AC1) ; morceaux stockés.
    let c = e[p + 10];
    n.extend(ecrire_bloc(&nidx, c));
    n.extend(ecrire_bloc(&nobj, c));
    let taille = (n.len() - ECART) as u32;
    pose32(&mut tete, t + 4, taille);
    n[..p].copy_from_slice(&tete);
    Ok(Some((n, faits)))
}

/// Remplace les animations dans un forge entier. Renvoie le nouveau fichier et les identifiants remplacés
/// (une fois par entrée qui les contenait).
pub fn remplacer(origine: &[u8], anims: &[(u64, Vec<u8>)]) -> Result<(Vec<u8>, Vec<u64>), String> {
    let voulues: HashMap<u64, &Vec<u8>> = anims.iter().map(|(i, b)| (*i, b)).collect();
    let lignes = lignes(origine)?;
    let mut f = origine.to_vec();
    let mut faits = vec![];
    for l in &lignes {
        if l.taille == 0 || l.position >= origine.len() { continue; }
        let fin = (l.position + l.taille as usize + 2048).min(origine.len());
        let Some((n, ids)) = reconstruire(&origine[l.position..fin], l, &voulues)? else { continue };
        while f.len() % 16 != 0 { f.push(0); }
        let pos = f.len();
        let taille = (n.len() - ECART) as u32;
        f.extend_from_slice(&n);
        pose64(&mut f, l.ligne, pos as u64);
        pose32(&mut f, l.ligne + 12, taille);
        pose32(&mut f, l.fiche, taille);
        let nom = String::from_utf8_lossy(&n[8..n.len().min(0x100)]).split('\0').next().unwrap_or("").to_string();
        println!("  {nom} : {} animation(s)", ids.len());
        faits.extend(ids);
    }
    if !faits.is_empty() { relire(&f, anims)?; }
    Ok((f, faits))
}

/// Relecture indépendante : chaque entrée qui contient une des animations doit la rendre à l'identique.
fn relire(f: &[u8], anims: &[(u64, Vec<u8>)]) -> Result<(), String> {
    let voulues: HashMap<u64, &Vec<u8>> = anims.iter().map(|(i, b)| (*i, b)).collect();
    for l in lignes(f)? {
        if l.taille == 0 || l.position >= f.len() { continue; }
        let fin = (l.position + l.taille as usize + 2048).min(f.len());
        let e = &f[l.position..fin];
        let Some(p) = debut_blocs(e) else { continue };
        let Ok((idx, suite)) = bloc(e, p, usize::MAX) else { continue };
        let Some(liste) = index(&idx) else { continue };
        if !liste.iter().any(|(id, _)| voulues.contains_key(id)) { continue; }
        let (objets, _) = bloc(e, suite, usize::MAX)?;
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
