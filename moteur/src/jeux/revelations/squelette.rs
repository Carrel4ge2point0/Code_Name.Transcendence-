//! Squelette d'Ezio dans Revelations (type 24aecb7c, « Human Body »). Comme Mirage, chaque os suit le
//! marqueur 49 10 74 95, mais les références tiennent sur 32 bits :
//!
//! ```text
//!   identifiant de l'objet os u32 | 49 10 74 95 | identifiant de l'os u32
//!   parent : 03 (aucun) ou 02 + identifiant d'objet u32 | os miroir : idem
//!   position locale 3 × f32 (+ 1 f32) | rotation locale 4 × f32 (x, y, z, w)
//! ```
use serde_json::{json, Value};

const MARQUE: [u8; 4] = [0x49, 0x10, 0x74, 0x95];
const NOMS: &str = include_str!("../mirage/noms_os.json");

fn u32_a(b: &[u8], p: usize) -> Result<u32, String> {
    b.get(p..p + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or_else(|| "squelette tronqué".into())
}
fn f32s(b: &[u8], p: usize, n: usize) -> Result<Vec<f32>, String> {
    (0..n).map(|i| u32_a(b, p + 4 * i).map(f32::from_bits)).collect()
}
/// Référence à un objet : (identifiant ou rien, octets lus).
fn reference(b: &[u8], p: usize) -> Result<(Option<u32>, usize), String> {
    match b.get(p) {
        Some(3) => Ok((None, 1)),
        Some(_) => Ok((Some(u32_a(b, p + 1)?), 5)),
        None => Err("squelette tronqué".into()),
    }
}

/// Position et rotation (x, y, z, w) d'un os dans le repère de son parent, à partir des deux dans le repère du personnage.
fn local(pt: &[f32], pq: &[f32], t: &[f32], q: &[f32]) -> (Vec<f64>, Vec<f64>) {
    let f = |v: &[f32]| v.iter().map(|&x| x as f64).collect::<Vec<f64>>();
    let (pt, pq, t, q) = (f(pt), f(pq), f(t), f(q));
    let inv = [-pq[0], -pq[1], -pq[2], pq[3]];
    let mul = |a: &[f64], b: &[f64]| vec![
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2]];
    let d = [t[0] - pt[0], t[1] - pt[1], t[2] - pt[2], 0.0];
    let p = mul(&mul(&inv, &d), &pq);
    (p[..3].to_vec(), mul(&inv, &q))
}

pub fn document(sk: &[u8], jeu: &str) -> Result<Value, String> {
    let noms: Value = serde_json::from_str(NOMS).map_err(|e| e.to_string())?;
    let marques: Vec<usize> = (4..sk.len().saturating_sub(8)).filter(|&p| sk[p..p + 4] == MARQUE).collect();
    if marques.is_empty() { return Err("aucun os trouvé dans le squelette".into()); }
    let mut os_ = vec![];
    for &m in &marques {
        let (objet, h) = (u32_a(sk, m - 4)?, u32_a(sk, m + 4)?);
        let mut p = m + 8;
        let (parent, n) = reference(sk, p)?; p += n;
        let (_, n) = reference(sk, p)?; p += n;
        os_.push((objet, h, parent, f32s(sk, p, 3)?, f32s(sk, p + 16, 4)?));
    }
    // Le fichier donne chaque os dans le repère du personnage (vérifié : ces valeurs, prises telles quelles,
    // coïncident à 0,1° près avec le squelette d'Arno composé os par os). Le JSON veut le repère du parent.
    let parents: Vec<Option<usize>> = os_.iter().map(|o| o.2.and_then(|r| os_.iter().position(|x| x.0 == r))).collect();
    let os_json: Vec<Value> = os_.iter().enumerate().map(|(i, (_, h, _, t, q))| {
        let id = format!("{h:08x}");
        let (t, q) = match parents[i] {
            Some(p) => local(&os_[p].3, &os_[p].4, t, q),
            None => (t.iter().map(|&x| x as f64).collect(), q.iter().map(|&x| x as f64).collect()),
        };
        json!({"Id": h.to_string(), "Nom": noms.get(&id).and_then(|v| v.as_str()).unwrap_or(&id), "Parent": parents[i],
               "LocalPosition": t, "LocalRotation": q})
    }).collect();
    Ok(json!({"Format": "AC-Animations-squelette/1", "Nom": "Human Body (Ezio)", "Jeu": jeu, "Os": os_json}))
}
