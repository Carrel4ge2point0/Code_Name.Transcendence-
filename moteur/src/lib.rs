//! Bibliothèque commune aux modules d'AC Animations : dossier de travail, index, empreintes.
//! Tout ce qui dépend d'un jeu (archives, format des animations, squelette, fichier patch) est dans
//! `jeux/`, derrière le trait `jeux::Jeu`.
pub mod auto;
pub mod jeux;
pub mod transposer;
pub mod travail;

use serde_json::Value;
use std::fs;
use std::path::Path;

pub type Res<T> = Result<T, String>;

pub struct Ligne { pub forge: String, pub id: u64, pub nom: String }

/// index.tsv du dossier de travail (écrit par l'extracteur).
pub fn lire_index(travail: &Path) -> Res<Vec<Ligne>> {
    let t = fs::read_to_string(travail.join("index.tsv"))
        .map_err(|_| "index.tsv absent : lancer d'abord l'extracteur (« acanim-extraire indexer »)".to_string())?;
    Ok(t.lines().skip(1).filter_map(|l| {
        let c: Vec<&str> = l.split('\t').collect();
        let id = u64::from_str_radix(c.get(1)?.trim_start_matches("0x"), 16).ok()?;
        Some(Ligne { forge: c[0].into(), id, nom: c.get(2).unwrap_or(&"").to_string() })
    }).collect())
}

/// Empreinte FNV-1a 64 bits (contrôle des copies et des moules).
pub fn empreinte(b: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for x in b { h ^= *x as u64; h = h.wrapping_mul(0x100000001b3); }
    format!("{h:016x}")
}

/// Nom de fichier sûr pour une animation (même règle dans l'add-on Blender).
pub fn nom_fichier(nom: &str, id: u64) -> String {
    let propre: String = nom.chars().map(|c| if c.is_ascii_alphanumeric() || "_-.".contains(c) { c } else { '_' }).collect();
    if propre.is_empty() { format!("{id:x}") } else { propre }
}

pub fn lire_json(chemin: &Path) -> Res<Value> {
    serde_json::from_slice(&fs::read(chemin).map_err(|e| format!("{} : {e}", chemin.display()))?).map_err(|e| format!("{} : {e}", chemin.display()))
}

/// Point d'entrée commun : affiche l'erreur et sort avec le code 1.
pub fn terminer(r: Res<()>) {
    if let Err(e) = r { eprintln!("ERREUR : {e}"); std::process::exit(1); }
}

/// Commande système lancée sans fenêtre de console (le programme tout-en-un n'a pas de console).
pub fn commande(programme: &str) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(programme);
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    c
}
