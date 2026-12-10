//! Squelette d'Arno : ACU_BaseSkeleton_Male (type 24aecb7c, comme Mirage), dans DataPC.forge.
//!
//! Chaque os suit la marque 49 10 74 95 (identifiant d'objet u64 juste avant) :
//! hachage du nom u32, parent (03 = aucun, sinon 01|02 + identifiant d'objet u64), un second lien
//! (même codage), puis pose globale (position f32×4, rotation f32×4) et pose locale (idem).
//! Vérifié : les poses locales recomposées redonnent les globales (écart 1e-6).
use serde_json::{json, Value};

pub const FORGE: &str = "DataPC.forge";
pub const IDENTIFIANT: u64 = 0x6a522da4d;
const MARQUE: [u8; 4] = [0x49, 0x10, 0x74, 0x95];
/// Noms des os connus par leur hachage (ceux de Mirage ; les mêmes os ont le même hachage).
const NOMS: &str = include_str!("../mirage/noms_os.json");

fn f32s(b: &[u8], p: usize, n: usize) -> Result<Vec<f32>, String> {
    (0..n).map(|i| b.get(p + 4 * i..p + 4 * i + 4).map(|s| f32::from_le_bytes(s.try_into().unwrap())).ok_or("squelette tronqué".to_string())).collect()
}

fn lien(sk: &[u8], p: &mut usize) -> Result<Option<u64>, String> {
    match *sk.get(*p).ok_or("squelette tronqué")? {
        3 => { *p += 1; Ok(None) }
        1 | 2 => { let r = u64::from_le_bytes(sk.get(*p + 1..*p + 9).ok_or("squelette tronqué")?.try_into().unwrap()); *p += 9; Ok(Some(r)) }
        x => Err(format!("lien d'os inconnu ({x:#x})")),
    }
}

pub fn document(sk: &[u8]) -> Result<Value, String> { document_nomme(sk, "ACU_BaseSkeleton_Male") }

/// Même lecture pour un autre squelette de ce format (AC III : « Human Body » de Connor).
pub fn document_nomme(sk: &[u8], nom: &str) -> Result<Value, String> {
    let noms: Value = serde_json::from_str(NOMS).map_err(|e| e.to_string())?;
    let marques: Vec<usize> = (8..sk.len().saturating_sub(4)).filter(|&p| sk[p..p + 4] == MARQUE).collect();
    if marques.is_empty() { return Err("aucun os trouvé dans le squelette".into()); }
    let mut os_ = vec![];
    for &m in &marques {
        let objet = u64::from_le_bytes(sk[m - 8..m].try_into().unwrap());
        let h = u32::from_le_bytes(sk.get(m + 4..m + 8).ok_or("tronqué")?.try_into().unwrap());
        let mut p = m + 8;
        let parent = lien(sk, &mut p)?;
        lien(sk, &mut p)?;
        os_.push((objet, h, parent, f32s(sk, p + 32, 3)?, f32s(sk, p + 48, 4)?));
    }
    let bones: Vec<Value> = os_.iter().map(|(_, h, r, t, q)| {
        let id = format!("{h:08x}");
        let parent = r.and_then(|r| os_.iter().position(|o| o.0 == r));
        json!({"Id": h.to_string(), "Nom": noms.get(&id).and_then(|v| v.as_str()).unwrap_or(&id), "Parent": parent,
               "LocalPosition": t, "LocalRotation": q})
    }).collect();
    Ok(json!({"Format": "AC-Animations-squelette/1", "Nom": nom, "Os": bones}))
}
