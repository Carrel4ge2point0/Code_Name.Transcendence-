//! Paquets d'animations (Valhalla : `ACK_Main_DEV`, identifiant 0x7907f4fdbe) : une ressource qui
//! recopie bout à bout des centaines d'animations. Le jeu y prend ses vaults plutôt que dans les
//! animations séparées (validé en jeu le 6 déc. 2026 : les 14 vaults R&A passent).
//!
//! Structure d'une entrée de paquet dans un .forge :
//! - bloc 1 : index = u16 nombre, puis par objet (u64 identifiant, u32 taille, u16) ; les objets sont
//!   consécutifs dans le bloc 2 et la somme des tailles vaut la longueur du bloc 2 ;
//! - bloc 2 : les objets ; une animation y garde son en-tête (type 0fa3067f, champ taille, nom clair ou chiffré)
//!   suivi du même corps que la ressource séparée.
//!
//! On remplace le corps des animations voulues, on corrige le champ taille et l'index, puis on range les
//! deux blocs **sans compression** : le jeu refuse nos paquets recompressés en Oodle (plantage à l'écran
//! titre), il accepte les blocs stockés. L'entrée, plus grosse, est ajoutée en fin de fichier et la table
//! pointe dessus ; les octets d'origine restent en place.
use super::ecrire::{adler0, MAGIE};
use crate::Res;
use std::collections::HashMap;

const TYPE_ANIM: [u8; 4] = [0x7f, 0x06, 0xa3, 0x0f];

fn u32_a(b: &[u8], i: usize) -> Res<usize> {
    b.get(i..i + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize).ok_or_else(|| "paquet tronqué".into())
}
fn u64_a(b: &[u8], i: usize) -> Res<u64> {
    b.get(i..i + 8).map(|x| u64::from_le_bytes(x.try_into().unwrap())).ok_or_else(|| "paquet tronqué".into())
}

/// Un bloc décodé : en-tête (7 octets après la magie), taille brute du 1er morceau, données.
struct Bloc { entete: [u8; 7], morceau: usize, donnees: Vec<u8> }

fn decoder_blocs(e: &[u8]) -> Res<Vec<Bloc>> {
    let mut v = vec![];
    let mut p = 0;
    while p + 19 <= e.len() && e[p..p + 8] == MAGIE {
        let m = u32_a(e, p + 15)?;
        let mut entete = [0u8; 7];
        entete.copy_from_slice(&e[p + 8..p + 15]);
        let mut cur = p + 19 + 8 * m;
        let mut donnees = vec![];
        for c in 0..m {
            let (brut, comp) = (u32_a(e, p + 19 + 8 * c)?, u32_a(e, p + 23 + 8 * c)?);
            let d = e.get(cur + 4..cur + 4 + comp).ok_or("morceau hors de l'entrée")?;
            if brut == comp { donnees.extend_from_slice(d); } else {
                let debut = donnees.len();
                donnees.resize(debut + brut, 0);
                let n = oozextract::Extractor::new().read_from_slice(d, &mut donnees[debut..]).map_err(|x| format!("décompression : {x:?}"))?;
                if n != brut { return Err(format!("décompression : {n} octets au lieu de {brut}")); }
            }
            cur += 4 + comp;
        }
        v.push(Bloc { entete, morceau: u32_a(e, p + 19)?.max(1), donnees });
        p = cur;
    }
    Ok(v)
}

/// Bloc stocké (sans compression), découpé comme l'original.
fn bloc_stocke(d: &[u8], entete: &[u8; 7], morceau: usize) -> Vec<u8> {
    let ms: Vec<&[u8]> = if d.is_empty() { vec![d] } else { d.chunks(morceau).collect() };
    let mut s = MAGIE.to_vec();
    s.extend_from_slice(entete);
    s.extend_from_slice(&(ms.len() as u32).to_le_bytes());
    for m in &ms { for _ in 0..2 { s.extend_from_slice(&(m.len() as u32).to_le_bytes()); } }
    for m in &ms { s.extend_from_slice(&adler0(m).to_le_bytes()); s.extend_from_slice(m); }
    s
}

/// Longueur du nom tel qu'il est rangé (clair, ou chiffré par blocs de 16 octets).
fn longueur_nom(brut: usize) -> usize {
    if brut & 0x4000_0000 != 0 { (brut & 0x3fff_ffff).div_ceil(16) * 16 } else { brut }
}

/// Remplace dans une entrée de paquet les animations présentes dans `anims` (identifiant -> ressource
/// réencodée, nom chiffré ou clair). Rend la nouvelle entrée, ses deux blocs décodés attendus, et les
/// identifiants remplacés ; `None` si le paquet n'en contient aucune.
fn remplacer_entree(e: &[u8], anims: &HashMap<u64, &Vec<u8>>) -> Res<Option<(Vec<u8>, Vec<u64>)>> {
    let mut b = decoder_blocs(e)?;
    if b.len() != 2 { return Err(format!("paquet : {} blocs au lieu de 2", b.len())); }
    let objets = std::mem::take(&mut b[1].donnees);
    let index = &mut b[0].donnees;
    let nb = u16::from_le_bytes([index[0], index[1]]) as usize;
    if index.len() != 2 + 14 * nb { return Err("paquet : index inattendu".into()); }
    let ids: Vec<u64> = (0..nb).map(|j| u64_a(index, 2 + 14 * j)).collect::<Res<_>>()?;
    let tailles: Vec<usize> = (0..nb).map(|j| u32_a(index, 10 + 14 * j)).collect::<Res<_>>()?;
    if tailles.iter().sum::<usize>() != objets.len() { return Err("paquet : l'index ne couvre pas le contenu".into()); }
    let mut nouveaux = Vec::with_capacity(objets.len() + (1 << 20));
    let (mut pos, mut faits) = (0usize, vec![]);
    for j in 0..nb {
        let obj = &objets[pos..pos + tailles[j]];
        match anims.get(&ids[j]) {
            Some(r) if obj.len() >= 12 && obj[..4] == TYPE_ANIM => {
                let lg = longueur_nom(u32_a(obj, 8)?);
                let lr = longueur_nom(u32_a(r, 8)?);
                let corps = r.get(12 + lr..).ok_or("ressource réencodée trop courte")?;
                let taille = 12 + lg + corps.len();
                let champ = u32_a(obj, 4)? as i64 + taille as i64 - obj.len() as i64;
                nouveaux.extend_from_slice(&TYPE_ANIM);
                nouveaux.extend_from_slice(&(champ as u32).to_le_bytes());
                nouveaux.extend_from_slice(&obj[8..12 + lg]);
                nouveaux.extend_from_slice(corps);
                index[10 + 14 * j..14 + 14 * j].copy_from_slice(&(taille as u32).to_le_bytes());
                faits.push(ids[j]);
            }
            _ => nouveaux.extend_from_slice(obj),
        }
        pos += tailles[j];
    }
    if faits.is_empty() { return Ok(None); }
    let mut ne = bloc_stocke(&b[0].donnees, &b[0].entete, b[0].morceau);
    ne.extend(bloc_stocke(&nouveaux, &b[1].entete, b[1].morceau));
    // relecture
    let r = decoder_blocs(&ne)?;
    if r.len() != 2 || r[0].donnees != b[0].donnees || r[1].donnees != nouveaux { return Err("paquet : relecture différente".into()); }
    Ok(Some((ne, faits)))
}

/// Applique le remplacement aux paquets `paquets` d'un .forge (octets complets du fichier d'origine).
/// Rend le nouveau fichier et les identifiants remplacés (vide : rien à faire, fichier inchangé).
pub fn remplacer_dans_forge(f: &[u8], paquets: &[u64], anims: &[(u64, Vec<u8>)]) -> Res<(Vec<u8>, Vec<u64>)> {
    if f.len() < 21 || &f[..9] != b"scimitar\0" { return Err("pas un .forge".into()); }
    let t = u64_a(f, 13)? as usize;
    let n = u32_a(f, t)?;
    let table = u64_a(f, t + 0x34)? as usize;
    let carte: HashMap<u64, &Vec<u8>> = anims.iter().map(|(i, r)| (*i, r)).collect();
    let mut sortie = f.to_vec();
    let mut faits = vec![];
    for k in 0..n {
        let o = table + 20 * k;
        let id = u64_a(f, o + 8)?;
        if !paquets.contains(&id) { continue; }
        let (p, l) = (u64_a(f, o)? as usize, u32_a(f, o + 16)?);
        let e = f.get(p..p + l).ok_or("entrée hors du fichier")?;
        let Some((ne, ids)) = remplacer_entree(e, &carte)? else { continue };
        let fin = sortie.len().div_ceil(0x8000) * 0x8000;
        sortie.resize(fin, 0);
        sortie.extend_from_slice(&ne);
        sortie[o..o + 8].copy_from_slice(&(fin as u64).to_le_bytes());
        sortie[o + 16..o + 20].copy_from_slice(&(ne.len() as u32).to_le_bytes());
        faits.extend(ids);
    }
    let l = sortie.len().div_ceil(0x8000) * 0x8000;
    sortie.resize(l, 0);
    Ok((sortie, faits))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn objet(nom: &[u8], corps: &[u8], chiffre: bool) -> Vec<u8> {
        let lg = if chiffre { nom.len().div_ceil(16) * 16 } else { nom.len() };
        let mut o = TYPE_ANIM.to_vec();
        o.extend_from_slice(&((12 + lg + corps.len() - 100) as u32).to_le_bytes());
        o.extend_from_slice(&((nom.len() as u32) | if chiffre { 0x4000_0000 } else { 0 }).to_le_bytes());
        let mut n = nom.to_vec(); n.resize(lg, 0xAA); o.extend(n); o.extend_from_slice(corps); o
    }
    #[test]
    fn remplacement() {
        let objs = [(1u64, vec![9u8; 40]), (2, objet(b"Vault_A", &[1; 300], false)), (3, objet(b"Vault_B", &[2; 200], true))];
        let mut index = (objs.len() as u16).to_le_bytes().to_vec();
        for (i, o) in &objs { index.extend_from_slice(&i.to_le_bytes()); index.extend_from_slice(&(o.len() as u32).to_le_bytes()); index.extend_from_slice(&[0, 0]); }
        let contenu: Vec<u8> = objs.iter().flat_map(|o| o.1.clone()).collect();
        let h = [3u8, 0, 8, 0, 0, 4, 0x80];
        let mut e = bloc_stocke(&index, &h, 0x40000); e.extend(bloc_stocke(&contenu, &h, 64));
        let notre = objet(b"chiffre", &[7; 150], true);
        let carte: HashMap<u64, &Vec<u8>> = [(3u64, &notre)].into_iter().collect();
        let (ne, faits) = remplacer_entree(&e, &carte).unwrap().unwrap();
        assert_eq!(faits, vec![3]);
        let b = decoder_blocs(&ne).unwrap();
        let attendu = objet(b"Vault_B", &[7; 150], true);
        assert_eq!(&b[1].donnees[b[1].donnees.len() - attendu.len()..], &attendu[..]);
        assert_eq!(u32_a(&b[0].donnees, 10 + 28).unwrap(), attendu.len());
        assert_eq!(&b[1].donnees[..340], &contenu[..340]);
    }
}
