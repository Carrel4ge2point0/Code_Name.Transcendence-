//! Sortie Unity : Unity range ses animations dans de grosses entrées (des milliers de ressources) et ses
//! propres patchs remplacent une entrée entière (même identifiant d'entrée). On fait pareil :
//!
//! 1. on reprend l'entrée d'origine (dans DataPC.forge) ; les morceaux compressés avant la première
//!    ressource modifiée sont recopiés tels quels, la suite est réécrite non compressée (morceaux stockés) ;
//! 2. on la pose dans DataPC_patch_01.forge, que le jeu lit par-dessus DataPC.forge, à côté des entrées
//!    d'Ubisoft (gardées telles quelles).
//!
//! Format du .forge (version 0x1b) : en-tête « scimitar » jusqu'à 0x41a, descripteurs, table des entrées
//! (capacité = n + 1, 20 octets chacune), table des métadonnées (192 octets par entrée : taille, type,
//! suivant/précédent, nom…), table des dossiers (176 × capacité + 1 octets), puis les données.
use super::forge::{adler0, MAGIE};
use std::collections::HashMap;

/// Marque posée dans les métadonnées des entrées que nous ajoutons (pour les retirer au passage suivant).
const MARQUE_ACANIM: [u8; 4] = *b"ACNM";
const MORCEAU: usize = 0x8000;
const DESC: usize = 0x41a;

fn u16_a(b: &[u8], i: usize) -> usize { u16::from_le_bytes(b[i..i + 2].try_into().unwrap()) as usize }
fn u32_a(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64_a(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }

struct Bloc { morceaux: Vec<(usize, usize, usize)> } // (brut, stocké, position des données)

fn lire_bloc(e: &[u8], p: usize) -> Result<(Bloc, usize), String> {
    if e.get(p..p + 8) != Some(&MAGIE[..]) { return Err("bloc attendu".into()); }
    let n = u32_a(e, p + 15) as usize;
    let mut cur = p + 19 + 4 * n;
    let mut m = vec![];
    for c in 0..n {
        let br = match u16_a(e, p + 19 + 4 * c) { 0 => 0x10000, x => x };
        let st = match u16_a(e, p + 21 + 4 * c) { 0 => 0x10000, x => x };
        m.push((br, st, cur + 4));
        cur += 4 + st;
    }
    if cur > e.len() { return Err("bloc tronqué".into()); }
    Ok((Bloc { morceaux: m }, cur))
}

fn decompresser(e: &[u8], (br, st, pos): (usize, usize, usize)) -> Result<Vec<u8>, String> {
    let x = &e[pos..pos + st];
    if br == st { Ok(x.to_vec()) } else { super::lzo::decompresser(x, br) }
}

/// Écrit un bloc : morceaux déjà prêts (brut, octets stockés).
fn ecrire_bloc(morceaux: &[(usize, &[u8])]) -> Vec<u8> {
    let mut s = MAGIE.to_vec();
    s.extend_from_slice(&[0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x80]);
    s.extend_from_slice(&(morceaux.len() as u32).to_le_bytes());
    for (br, x) in morceaux {
        s.extend_from_slice(&((*br & 0xffff) as u16).to_le_bytes());
        s.extend_from_slice(&((x.len() & 0xffff) as u16).to_le_bytes());
    }
    for (_, x) in morceaux { s.extend_from_slice(&adler0(x).to_le_bytes()); s.extend_from_slice(x); }
    s
}

/// Découpe en morceaux de 0x8000 et compresse chacun en LZO1X (stocké tel quel si ça ne gagne rien),
/// avec relecture de chaque morceau compressé.
fn compresser_morceaux(d: &[u8]) -> Result<Vec<(usize, Vec<u8>)>, String> {
    d.chunks(MORCEAU).map(|c| {
        let z = super::lzo::compresser(c);
        if z.len() >= c.len() { return Ok((c.len(), c.to_vec())); }
        if super::lzo::decompresser(&z, c.len())? != c { return Err("compression LZO : relecture différente".into()); }
        Ok((c.len(), z))
    }).collect()
}

/// Remplace des ressources (identifiant -> nouveaux octets) dans une entrée brute d'Unity.
pub fn remplacer_dans_entree(e: &[u8], nouvelles: &HashMap<u64, Vec<u8>>) -> Result<Vec<u8>, String> {
    let (b1, fin1) = lire_bloc(e, 0)?;
    let (b2, fin2) = lire_bloc(e, fin1)?;
    if fin2 != e.len() { return Err("entrée : plus de deux blocs".into()); }
    let mut fiche = vec![];
    for &m in &b1.morceaux { fiche.extend(decompresser(e, m)?); }
    let liste = super::forge::fiche(&fiche).ok_or("fiche d'entrée illisible")?;
    // Position de chaque ressource dans les données ; on modifie la taille dans la fiche.
    let (mut o, mut premier) = (0usize, usize::MAX);
    let mut places = vec![];
    for (k, (id, n)) in liste.iter().enumerate() {
        if let Some(r) = nouvelles.get(id) {
            premier = premier.min(o);
            fiche[10 + 14 * k..14 + 14 * k].copy_from_slice(&(r.len() as u32).to_le_bytes());
        }
        places.push((*id, o, *n));
        o += n;
    }
    if premier == usize::MAX { return Err("aucune des ressources demandées n'est dans cette entrée".into()); }
    // Morceaux recopiés : ceux qui finissent avant la première ressource modifiée.
    let (mut garde, mut fin_garde) = (0usize, 0usize);
    while garde < b2.morceaux.len() && fin_garde + b2.morceaux[garde].0 <= premier { fin_garde += b2.morceaux[garde].0; garde += 1; }
    // Reste des données, décompressé puis reconstruit avec les nouvelles ressources.
    let mut ancien = vec![];
    for &m in &b2.morceaux[garde..] { ancien.extend(decompresser(e, m)?); }
    let mut nouveau = vec![];
    for (id, debut, n) in &places {
        if debut + n <= fin_garde { continue; }
        if *debut < fin_garde {
            // Ressource à cheval sur le dernier morceau gardé : on n'en garde que la partie déjà écrite.
            if nouvelles.contains_key(id) { return Err("ressource modifiée à cheval sur la partie gardée".into()); }
            nouveau.extend_from_slice(&ancien[..debut + n - fin_garde]);
            continue;
        }
        let (a, b) = (debut - fin_garde, debut + n - fin_garde);
        match nouvelles.get(id) { Some(r) => nouveau.extend_from_slice(r), None => nouveau.extend_from_slice(ancien.get(a..b).ok_or("données d'entrée tronquées")?) }
    }
    // Bloc 1 : la fiche, recompressée.
    let c1 = compresser_morceaux(&fiche)?;
    let m1: Vec<(usize, &[u8])> = c1.iter().map(|(br, x)| (*br, &x[..])).collect();
    let mut s = ecrire_bloc(&m1);
    // Bloc 2 : morceaux d'origine gardés (octets stockés recopiés), puis le reste recompressé.
    // Recompresser compte : le jeu plante si l'entrée grossit trop (essai : 143 Mo au lieu de 123 Mo, non compressé).
    let c2 = compresser_morceaux(&nouveau)?;
    let mut m2: Vec<(usize, &[u8])> = b2.morceaux[..garde].iter().map(|&(br, st, pos)| (br, &e[pos..pos + st])).collect();
    m2.extend(c2.iter().map(|(br, x)| (*br, &x[..])));
    s.extend(ecrire_bloc(&m2));
    Ok(s)
}

/// Une entrée du .forge à écrire : identifiant, octets, fiche de métadonnées (192 octets).
pub struct Entree { pub id: u64, pub octets: Vec<u8>, pub meta: Vec<u8> }

/// Entrées d'un .forge Unity (avec leur fiche de métadonnées), sans celles que nous avions ajoutées.
pub fn entrees_d_origine(b: &[u8]) -> Result<(Vec<Entree>, Vec<u8>), String> {
    if b.len() < 0x476 || &b[..9] != b"scimitar\0" { return Err("pas un .forge".into()); }
    let n = u32_a(b, DESC) as usize;
    let table = u64_a(b, DESC + 0x34) as usize;
    let meta = u64_a(b, DESC + 0x4c) as usize;
    let dossiers = u64_a(b, DESC + 0x54) as usize;
    let mut v = vec![];
    for k in 0..n {
        let o = table + 20 * k;
        let (p, id, t) = (u64_a(b, o) as usize, u64_a(b, o + 8), u32_a(b, o + 16) as usize);
        let m = b.get(meta + 192 * k..meta + 192 * (k + 1)).ok_or("métadonnées tronquées")?.to_vec();
        if m[40..44] == MARQUE_ACANIM { continue; }
        v.push(Entree { id, octets: b.get(p..p + t).ok_or("entrée hors du fichier")?.to_vec(), meta: m });
    }
    // Table des dossiers : la partie utile (en tête) est recopiée.
    let premiere = (0..n).map(|k| u64_a(b, table + 20 * k) as usize).min().unwrap_or(b.len());
    let d = b.get(dossiers..premiere.min(dossiers + 352)).ok_or("table des dossiers absente")?.to_vec();
    Ok((v, d))
}

/// Fabrique un .forge : `origine` = entrées d'origine (services 0x10 et 0x91 compris), `ajouts` = nos entrées.
pub fn fabriquer(entete: &[u8], dossiers: &[u8], origine: Vec<Entree>, ajouts: Vec<Entree>) -> Vec<u8> {
    let ids: Vec<u64> = ajouts.iter().map(|e| e.id).collect();
    let (mut tout, mut services): (Vec<Entree>, Vec<Entree>) = origine.into_iter().filter(|e| !ids.contains(&e.id)).partition(|e| e.id != 0x10 && e.id != 0x91);
    for mut a in ajouts { a.meta[40..44].copy_from_slice(&MARQUE_ACANIM); tout.push(a); }
    tout.append(&mut services);
    let n = tout.len();
    let cap = n + 1;
    let table = 0x476usize;
    let meta = table + 20 * cap;
    let dos = meta + 192 * cap;
    let debut = dos + 176 * cap + 1;
    let mut s = entete[..DESC].to_vec();
    let mut d = vec![];
    d.extend_from_slice(&(n as u32).to_le_bytes()); d.extend_from_slice(&2u32.to_le_bytes()); d.extend_from_slice(&[0; 12]); d.extend_from_slice(&[0xff; 8]);
    d.extend_from_slice(&(cap as u32).to_le_bytes()); d.extend_from_slice(&1u32.to_le_bytes()); d.extend_from_slice(&0x446u64.to_le_bytes());
    d.extend_from_slice(&(n as u32).to_le_bytes()); d.extend_from_slice(&2u32.to_le_bytes()); d.extend_from_slice(&(table as u64).to_le_bytes());
    d.extend_from_slice(&[0xff; 8]); d.extend_from_slice(&0u32.to_le_bytes()); d.extend_from_slice(&(n as u32).to_le_bytes());
    d.extend_from_slice(&(meta as u64).to_le_bytes()); d.extend_from_slice(&(dos as u64).to_le_bytes());
    s.extend(d);
    let mut pos = debut;
    for e in &tout {
        s.extend_from_slice(&(pos as u64).to_le_bytes()); s.extend_from_slice(&e.id.to_le_bytes()); s.extend_from_slice(&(e.octets.len() as u32).to_le_bytes());
        pos += e.octets.len();
    }
    s.resize(meta, 0);
    for (k, e) in tout.iter().enumerate() {
        let mut m = e.meta.clone();
        m[0..4].copy_from_slice(&(e.octets.len() as u32).to_le_bytes());
        m[28..32].copy_from_slice(&(if k + 1 < n { (k + 1) as i32 } else { -1 }).to_le_bytes());
        m[32..36].copy_from_slice(&(if k > 0 { (k - 1) as i32 } else { -1 }).to_le_bytes());
        s.extend(m);
    }
    s.resize(dos, 0);
    let mut t = dossiers.to_vec();
    t[0..4].copy_from_slice(&((n - 1) as u32).to_le_bytes());
    s.extend(t);
    s.resize(debut, 0);
    for e in &tout { s.extend_from_slice(&e.octets); }
    s.resize(s.len().div_ceil(0x8000) * 0x8000, 0);
    s
}
