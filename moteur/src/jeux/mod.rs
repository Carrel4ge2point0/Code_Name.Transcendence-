//! Les jeux branchés sur AC Animations.
//!
//! Le chemin d'une animation est toujours le même :
//!
//! ```text
//!   ENTRÉE (propre au jeu)                 PIVOT (commun)                  SORTIE (propre au jeu)
//!   archives -> ressource -> Animation  ->  JSON AC-Animations/1  ->  Animation::encoder -> fichier patch
//!                         -> squelette  ->  JSON AC-Animations-squelette/1
//! ```
//!
//! Tout ce qui est commun (dossier de travail, index, manifeste, sauvegardes, copies vérifiées,
//! l'add-on Blender) ne connaît que le pivot. Pour brancher un autre jeu, il suffit d'écrire un
//! module dans `jeux/` qui implémente le trait [`Jeu`] et de l'ajouter à [`JEUX`] et à [`choisir`].
//! Le mode d'emploi pas à pas est dans `docs/AJOUTER-UN-JEU.md`.
pub mod ac3;
pub mod mirage;
pub mod origins;
pub mod revelations;
pub mod unity;
pub mod valhalla;

use crate::Res;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Jeux connus (nom passé à `--jeu`).
pub const JEUX: &[&str] = &["ac1", "ac3", "brotherhood", "mirage", "origins", "revelations", "unity", "valhalla"];

/// Une archive du jeu ouverte en lecture seule : une liste d'entrées, chacune avec son identifiant.
pub trait Archive {
    fn nombre(&self) -> usize;
    fn identifiant(&self, rang: usize) -> u64;
    /// Octets de la ressource au rang donné. `complete = false` : seulement le début
    /// (assez pour lire son type et son nom), pour indexer vite.
    fn ressource(&mut self, rang: usize, complete: bool) -> Res<Vec<u8>>;
    fn rang_de(&self, id: u64) -> Option<usize> { (0..self.nombre()).find(|&r| self.identifiant(r) == id) }
}

/// Une animation décodée : sait se décrire en JSON pivot et se réencoder à partir de ce JSON.
pub trait Animation {
    fn nom(&self) -> &str;
    fn duree(&self) -> f32;
    fn pistes(&self) -> usize;
    /// Pistes éditables dans le JSON (les autres sont gardées telles quelles, en hexadécimal).
    fn pistes_decodees(&self) -> usize;
    /// Pistes gardées telles quelles : (format interne, nombre de clés). Sert à mesurer ce qu'il reste à décoder.
    fn non_decodees(&self) -> Vec<(u8, usize)> { vec![] }
    /// JSON AC-Animations/1 (voir `docs/FORMAT.md`).
    fn document(&self) -> Value;
    /// Réencode le JSON (éventuellement modifié) dans le format du jeu, à partir de l'original.
    /// Le JSON non modifié doit redonner exactement [`Animation::original`].
    fn encoder(&self, doc: &Value) -> Res<Vec<u8>>;
    fn original(&self) -> &[u8];
}

/// Un jeu : comment lire ses archives (entrée) et comment y remettre des animations (sortie).
pub trait Jeu {
    /// Nom court, celui de `--jeu` (en minuscules).
    fn nom(&self) -> &'static str;
    /// Nom du processus du jeu (sans .exe) : on refuse de toucher aux fichiers s'il tourne.
    fn processus(&self) -> &'static str;

    // ------------------------------------------------------------ entrée
    /// Archives à indexer dans le dossier du jeu. `avec_mods` : inclure nos propres fichiers patch.
    fn archives(&self, dossier: &Path, avec_mods: bool) -> Res<Vec<PathBuf>>;
    /// Priorité d'une archive : si un identifiant est dans deux archives, la plus haute gagne (celle que le jeu charge).
    fn priorite(&self, _fichier: &str) -> u32 { 0 }
    fn ouvrir(&self, chemin: &Path) -> Res<Box<dyn Archive>>;
    /// Si la ressource (son début suffit) est une animation, son nom (vide s'il n'est pas lisible).
    fn animation(&self, debut: &[u8]) -> Option<String>;
    fn decoder(&self, ressource: Vec<u8>) -> Res<Box<dyn Animation>>;
    /// Squelette du personnage joué, en JSON AC-Animations-squelette/1.
    fn squelette(&self, dossier: &Path) -> Res<Value>;
    /// Autres squelettes au choix (ex. Origins : « femme »), pour `acanim-extraire squelette … VARIANTE`.
    fn variantes_squelette(&self) -> &'static [&'static str] { &[] }
    fn squelette_variante(&self, dossier: &Path, variante: &str) -> Res<Value> {
        let _ = dossier;
        Err(format!("squelette « {variante} » inconnu pour ce jeu (au choix : {})", self.variantes_squelette().join(", ")))
    }

    // ------------------------------------------------------------ sortie
    /// Nom du fichier posé dans le dossier du jeu (sauvegardé et remplacé par le replaceur).
    fn fichier_patch(&self) -> &'static str;
    /// Construit le contenu de ce fichier avec les animations réencodées (identifiant, octets).
    /// Doit relire son propre résultat et échouer si une animation n'y est pas à l'identique.
    fn fabriquer_patch(&self, dossier: &Path, anims: &[(u64, Vec<u8>)]) -> Res<Vec<u8>>;
    /// Fichiers du jeu (chemins relatifs au dossier du jeu) à modifier en plus du fichier patch, quand
    /// le jeu lit certaines animations ailleurs que par leur identifiant (Valhalla : paquets d'animations).
    /// Le replaceur les sauvegarde au premier passage et les reconstruit toujours depuis cette sauvegarde.
    fn annexes(&self) -> &'static [&'static str] { &[] }
    /// Nouveau contenu d'une annexe à partir de son original, `None` si aucune de ces animations n'y est.
    fn fabriquer_annexe(&self, _origine: &[u8], _anims: &[(u64, Vec<u8>)]) -> Res<Option<Vec<u8>>> { Ok(None) }
}

/// Jeu demandé par `--jeu`, sinon celui du manifeste du dossier de travail, sinon Mirage.
pub fn choisir(demande: Option<&str>, travail: Option<&Path>) -> Res<Box<dyn Jeu>> {
    let du_manifeste = travail.and_then(|t| crate::lire_json(&t.join("manifeste.json")).ok())
        .and_then(|m| m["Jeu"].as_str().map(String::from));
    if let (Some(d), Some(m)) = (demande, &du_manifeste) {
        if !d.eq_ignore_ascii_case(m) { return Err(format!("ce dossier de travail est pour {m}, pas {d} : prends un autre dossier")); }
    }
    let nom = demande.map(str::to_lowercase).or(du_manifeste).unwrap_or_else(|| "mirage".into());
    match nom.as_str() {
        "ac3" => Ok(Box::new(ac3::Ac3)),
        "mirage" => Ok(Box::new(mirage::Mirage)),
        "origins" => Ok(Box::new(origins::Origins)),
        "ac1" => Ok(Box::new(revelations::AC1)),
        "brotherhood" => Ok(Box::new(revelations::BROTHERHOOD)),
        "revelations" => Ok(Box::new(revelations::REVELATIONS)),
        "unity" => Ok(Box::new(unity::Unity)),
        "valhalla" => Ok(Box::new(valhalla::Valhalla)),
        _ => Err(format!("jeu inconnu : {nom} (connus : {})", JEUX.join(", "))),
    }
}

/// Retire `--jeu NOM` des arguments et le rend.
pub fn option_jeu(args: &mut Vec<String>) -> Res<Option<String>> {
    match args.iter().position(|a| a == "--jeu") {
        None => Ok(None),
        Some(i) if i + 1 < args.len() => { let n = args.remove(i + 1); args.remove(i); Ok(Some(n)) }
        Some(_) => Err(format!("--jeu sans nom (connus : {})", JEUX.join(", "))),
    }
}

// ---------------------------------------------------------------- outils partagés par les jeux Anvil

/// Fichiers d'une extension dans un dossier, triés, sans ceux de `exclus`.
pub fn fichiers(dossier: &Path, extension: &str, exclus: &[&str]) -> Res<Vec<PathBuf>> {
    let mut v: Vec<PathBuf> = fs::read_dir(dossier).map_err(|e| format!("{}: {e}", dossier.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == extension))
        .filter(|p| !exclus.iter().any(|m| p.file_name().is_some_and(|n| n == *m)))
        .collect();
    v.sort();
    if v.is_empty() { return Err(format!("aucun .{extension} dans {}", dossier.display())); }
    Ok(v)
}

/// Priorité Anvil : `X_patch_NN.forge` remplace `X.forge`, un patch plus récent remplace un plus ancien.
pub fn rang_patch(fichier: &str) -> u32 {
    fichier.rsplit("_patch_").next().filter(|_| fichier.contains("_patch_"))
        .and_then(|s| s.split('.').next()?.parse().ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rangs() {
        assert_eq!(rang_patch("DataPC.forge"), 0);
        assert_eq!(rang_patch("DataPC_patch_01.forge"), 1);
        assert_eq!(rang_patch("DataPC_SharedGroup_00_patch_01.forge"), 1);
        assert_eq!(rang_patch("DataPC_extra_patch_02.forge"), 2);
    }
    #[test]
    fn option() {
        let mut a: Vec<String> = ["indexer", "--jeu", "unity", "x"].iter().map(|s| s.to_string()).collect();
        assert_eq!(option_jeu(&mut a).unwrap().as_deref(), Some("unity"));
        assert_eq!(a, ["indexer", "x"]);
    }
}
