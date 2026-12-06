//! Lecture du squelette humain de Mirage (type 24aecb7c) : os, parent, pose de repos locale.
//! Repris de `Puppet Killer/outils/animations/squelette.py`. Chaque os suit le marqueur 49 10 74 95.
use serde_json::{json, Value};

pub const TYPE_SQUELETTE: u32 = 0x24aecb7c;
/// CHR_BaseSkeleton_Human_FULL (58 os), dans DataPC.forge.
pub const FORGE: &str = "DataPC.forge";
pub const IDENTIFIANT: u64 = 0x18cc2999098;
const MARQUE: [u8; 4] = [0x49, 0x10, 0x74, 0x95];
const NOMS: &str = include_str!("noms_os.json");

fn f32s(b: &[u8], p: usize, n: usize) -> Result<Vec<f32>, String> {
    (0..n).map(|i| b.get(p + 4 * i..p + 4 * i + 4).map(|s| f32::from_le_bytes(s.try_into().unwrap())).ok_or("squelette tronqué".to_string())).collect()
}

pub fn document(sk: &[u8]) -> Result<Value, String> { document_avec(sk, 28, 40, "CHR_BaseSkeleton_Human_FULL") }

/// Comme `document`, avec l'emplacement de la position et de la rotation locales dans la fiche d'un os
/// (Mirage : 28 et 40 ; Origins : 32 et 48), comptés depuis la fin de l'en-tête de l'os.
pub fn document_avec(sk: &[u8], dpos: usize, drot: usize, nom: &str) -> Result<Value, String> {
    let noms: Value = serde_json::from_str(NOMS).map_err(|e| e.to_string())?;
    let pos: Vec<usize> = (8..sk.len().saturating_sub(4)).filter(|&p| sk[p..p + 4] == MARQUE).collect();
    if pos.is_empty() { return Err("aucun os trouvé dans le squelette".into()); }
    let mut os_ = vec![];
    for &m in &pos {
        let h = u32::from_le_bytes(sk.get(m + 4..m + 8).ok_or("tronqué")?.try_into().unwrap());
        let mut p = m + 8;
        let ref_parent = if *sk.get(p).ok_or("tronqué")? == 3 { p += 1; None }
            else { let r = u16::from_le_bytes(sk.get(p + 1..p + 3).ok_or("tronqué")?.try_into().unwrap()); p += 9; Some(r) };
        p += 9;
        let obj = u16::from_le_bytes(sk[m - 8..m - 6].try_into().unwrap());
        os_.push((obj, h, ref_parent, f32s(sk, p + dpos, 3)?, f32s(sk, p + drot, 4)?));
    }
    let bones: Vec<Value> = os_.iter().map(|(_, h, r, t, q)| {
        let id = format!("{h:08x}");
        let parent = r.and_then(|r| os_.iter().position(|o| o.0 == r));
        json!({"Id": h.to_string(), "Nom": noms.get(&id).and_then(|v| v.as_str()).unwrap_or(&id), "Parent": parent,
               "LocalPosition": t, "LocalRotation": q})
    }).collect();
    Ok(json!({"Format": "AC-Animations-squelette/1", "Nom": nom, "Os": bones}))
}
