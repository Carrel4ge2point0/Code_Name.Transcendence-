//! Transposition d'une animation source (squelette de Mirage, par exemple une animation de Puppet Native)
//! sur une animation d'un autre jeu qui partage les identifiants d'os (AC1, Brotherhood, Revelations, AC III).
//!
//! Méthode, éprouvée en jeu sur les éjections de ces quatre opus (le reverse vault « R&A ») :
//! - rotations seulement : la trajectoire et les positions du jeu sont gardées ;
//! - le mouvement source est accéléré ou ralenti à la durée de l'animation du jeu ;
//! - les cuisses sont corrigées par l'écart entre une pose debout de chaque squelette (`corrections`) ;
//! - l'os « Reference » est recalé sur sa première clé dans le jeu ;
//! - une piste du jeu n'est remplacée que si elle est déjà une rotation animée, ou un renvoi `fe` (AC III)
//!   dont la piste désignée est une rotation (convertir un autre renvoi fait planter le jeu).
use crate::Res;
use serde_json::{json, Value};
use std::collections::HashMap;

pub type Q = [f64; 4];

fn mul(a: Q, b: Q) -> Q {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz]
}
fn inv(q: Q) -> Q { [-q[0], -q[1], -q[2], q[3]] }
fn norm(q: Q) -> Q {
    let n = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    if n == 0.0 { [0.0, 0.0, 0.0, 1.0] } else { q.map(|x| x / n) }
}
fn slerp(a: Q, mut b: Q, t: f64) -> Q {
    let mut d: f64 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
    if d < 0.0 { b = b.map(|x| -x); d = -d; }
    if d > 0.9995 { return norm([0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)); }
    let th = d.acos();
    let s = th.sin();
    [0, 1, 2, 3].map(|i| (((1.0 - t) * th).sin() * a[i] + (t * th).sin() * b[i]) / s)
}

/// Clés de rotation d'une piste : (image, quaternion).
type Cles = Vec<(f64, Q)>;

fn quat(v: &Value) -> Option<Q> {
    let a = v.as_array()?;
    if a.len() != 4 { return None; }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?, a[3].as_f64()?])
}

/// Pistes de rotation animées ou non, par identifiant d'os (la première trouvée pour chaque os).
pub fn rotations(doc: &Value) -> HashMap<String, Cles> {
    let mut r = HashMap::new();
    for t in doc["Tracks"].as_array().into_iter().flatten() {
        let Some(k) = t["Keyframes"].as_array() else { continue };
        if k.first().map_or(true, |c| c.get("LocalRotation").is_none()) { continue; }
        let cles: Option<Cles> = k.iter().map(|c| Some((c["Frame"].as_f64()?, quat(&c["LocalRotation"])?))).collect();
        if let (Some(id), Some(c)) = (t["TrackID"].as_str(), cles) { r.entry(id.to_string()).or_insert(c); }
    }
    r
}

fn a_l_image(cles: &Cles, f: f64) -> Q {
    if f <= cles[0].0 { return cles[0].1; }
    for w in cles.windows(2) {
        let ((fa, a), (fb, b)) = (w[0], w[1]);
        if fa <= f && f <= fb { return slerp(a, b, if fb > fa { (f - fa) / (fb - fa) } else { 0.0 }); }
    }
    cles[cles.len() - 1].1
}

/// Correction de chaque os demandé : passe d'une pose debout du squelette source à celle du jeu.
pub fn corrections(pose_source: &Value, pose_jeu: &Value, os: &[String]) -> HashMap<String, Q> {
    let (s, j) = (rotations(pose_source), rotations(pose_jeu));
    os.iter().filter_map(|id| Some((id.clone(), mul(j.get(id)?[0].1, inv(s.get(id)?[0].1))))).collect()
}

/// Ce qui change d'un jeu à l'autre.
pub struct Regles {
    /// Mode des temps d'un codec (tel qu'écrit dans le JSON) : 0 = images sur 1 octet, 1 = sur 2 octets, 2 = masque.
    pub mode: fn(u64) -> u8,
    /// AC III : une image de masque vaut deux images (les masques s'arrêtent à la mi-durée).
    pub masque_mi_echelle: bool,
    /// Famille (codec de base) de la piste désignée par un renvoi `fe` ; `None` : les renvois ne sont jamais convertis.
    pub famille_fe: Option<Box<dyn Fn(u32) -> Option<u8>>>,
}

/// Familles de rotation complète (codecs de base) : les seuls renvois `fe` qu'on peut convertir.
pub const FAMILLES_ROTATION: [u8; 5] = [3, 6, 9, 12, 15];

#[derive(Default, Debug, Clone, Copy)]
pub struct Bilan { pub en_clair: usize, pub fe_convertis: usize }

/// Transpose `source` sur `cible` (JSON AC-Animations/1 tous les deux). `reference` : identifiant de l'os
/// « Reference » du jeu. Rend la cible modifiée, prête pour l'encodeur du jeu.
pub fn transposer(source: &Value, cible: &Value, reference: &str, corr: &HashMap<String, Q>, r: &Regles) -> Res<(Value, Bilan)> {
    let src = rotations(source);
    if src.is_empty() { return Err("l'animation source n'a aucune piste de rotation".into()); }
    let fin_src = (source["Duration"].as_f64().ok_or("durée de la source absente")? * 60.0).round();
    let f_jeu = (cible["Duration"].as_f64().ok_or("durée de l'animation du jeu absente")? * 60.0).round() as u32;
    if f_jeu == 0 { return Err("animation du jeu de durée nulle".into()); }
    let mut doc = cible.clone();
    let mut bilan = Bilan::default();
    for t in doc["Tracks"].as_array_mut().ok_or("Tracks absent")? {
        let id = t["TrackID"].as_str().unwrap_or("").to_string();
        let Some(s) = src.get(&id) else { continue };
        let codec = t["codec"].as_u64().unwrap_or(0);
        let (images, echelle, premiere): (Vec<u32>, f64, Option<Q>) = if let Some(k) = t["Keyframes"].as_array() {
            if k.len() < 2 || k[0].get("LocalRotation").is_none() { continue; }
            let premiere = quat(&k[0]["LocalRotation"]);
            match (r.mode)(codec) {
                2 if r.masque_mi_echelle => ((0..=f_jeu / 2).step_by(2).collect(), 2.0, premiere),
                0 => ((0..=f_jeu.min(255)).step_by(2).collect(), 1.0, premiere),
                _ => ((0..=f_jeu).step_by(2).collect(), 1.0, premiere),
            }
        } else if codec == 0xfe {
            if id == reference { continue; }
            let Some(famille) = &r.famille_fe else { continue };
            let octets = t["PreserveHex"].as_str().and_then(|h| (0..h.len()).step_by(2).map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect::<Option<Vec<u8>>>());
            let Some(o) = octets.filter(|o| o.len() == 5) else { continue };
            if !famille(u32::from_le_bytes([o[1], o[2], o[3], o[4]])).is_some_and(|f| FAMILLES_ROTATION.contains(&f)) { continue; }
            // Rotation sur 4 octets (famille 9) ; temps sur 1 octet, ou 2 au-delà de 255 images.
            t.as_object_mut().unwrap().remove("PreserveHex");
            t["codec"] = json!(if f_jeu > 255 { 10 } else { 9 });
            bilan.fe_convertis += 1;
            ((0..=f_jeu).step_by(2).collect(), 1.0, None)
        } else { continue };
        let mut cles = vec![];
        for &f in &images {
            let mut q = a_l_image(s, f as f64 * echelle / f_jeu as f64 * fin_src);
            if let Some(c) = corr.get(&id) { q = mul(*c, q); }
            if id == reference {
                if let Some(p) = premiere { q = mul(mul(p, inv(s[0].1)), q); }
            }
            let q = norm(q);
            cles.push(json!({"Frame": f, "LocalRotation": q}));
        }
        if t.get("Keyframes").is_some() { bilan.en_clair += 1; }
        t["Keyframes"] = Value::Array(cles);
    }
    Ok((doc, bilan))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slerp_bornes() {
        let a = [0.0, 0.0, 0.0, 1.0];
        let b = [0.0, 0.0, (0.5f64).sin(), (0.5f64).cos()];
        let m = slerp(a, b, 0.5);
        assert!((m[2] - (0.25f64).sin()).abs() < 1e-9);
        assert_eq!(slerp(a, b, 0.0), a);
    }
    #[test]
    fn transpose_simple() {
        let src = json!({"Duration": 1.0, "Tracks": [{"TrackID": "7", "Keyframes": [
            {"Frame": 0, "LocalRotation": [0.0, 0.0, 0.0, 1.0]}, {"Frame": 60, "LocalRotation": [0.0, 1.0, 0.0, 0.0]}]}]});
        let cible = json!({"Duration": 0.5, "Tracks": [
            {"TrackID": "7", "codec": 9, "Keyframes": [{"Frame": 0, "LocalRotation": [0.0, 0.0, 0.0, 1.0]}, {"Frame": 30, "LocalRotation": [0.0, 0.0, 0.0, 1.0]}]},
            {"TrackID": "8", "codec": 9, "Keyframes": [{"Frame": 0, "LocalRotation": [0.0, 0.0, 0.0, 1.0]}, {"Frame": 30, "LocalRotation": [0.0, 0.0, 0.0, 1.0]}]},
            {"TrackID": "7", "codec": 254, "PreserveHex": "fe15000000"}]});
        let r = Regles { mode: |c| (c % 3) as u8, masque_mi_echelle: false, famille_fe: Some(Box::new(|v| if v == 0x15 { Some(9) } else { None })) };
        let (d, b) = transposer(&src, &cible, "0", &HashMap::new(), &r).unwrap();
        assert_eq!(b.en_clair, 1);
        assert_eq!(b.fe_convertis, 1);
        let k = d["Tracks"][0]["Keyframes"].as_array().unwrap();
        assert_eq!(k.len(), 16);
        assert!((k[15]["LocalRotation"][1].as_f64().unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(d["Tracks"][1], cible["Tracks"][1]);
        assert_eq!(d["Tracks"][2]["codec"], json!(9));
    }
}
