//! Mode tout-en-un : trouver les jeux installés, poser une animation sur un ensemble de mouvements du jeu
//! (pour l'instant les éjections murales), et tout remettre d'origine. Utilisé par `ac-animations`.
//!
//! « Installer » enchaîne ce que les modules font à la main :
//!   1. remettre le jeu d'origine si une installation précédente est en place (jamais deux couches) ;
//!   2. indexer le jeu (une fois, gardé dans le dossier de travail) et extraire les animations visées ;
//!   3. transposer l'animation choisie sur chacune (`transposer.rs`) ;
//!   4. réencoder et poser dans le jeu, avec sauvegarde (`travail::replacer`).
//! Le dossier de travail est `%LOCALAPPDATA%\AC Animations\<jeu>` (rien n'est écrit à côté du jeu).
use crate::jeux::{self, Jeu};
use crate::transposer::{self, Regles};
use crate::{lire_index, lire_json, nom_fichier, travail, Res};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Un jeu que le mode tout-en-un sait traiter.
pub struct Recette {
    /// Nom du jeu dans le moteur (`--jeu`).
    pub jeu: &'static str,
    pub titre: &'static str,
    /// Exécutable qui signale le dossier du jeu.
    pub exe: &'static str,
}

pub const RECETTES: &[Recette] = &[
    Recette { jeu: "ac1", titre: "Assassin's Creed", exe: "AssassinsCreed_Dx10.exe" },
    Recette { jeu: "brotherhood", titre: "Assassin's Creed Brotherhood", exe: "ACBSP.exe" },
    Recette { jeu: "revelations", titre: "Assassin's Creed Revelations", exe: "ACRSP.exe" },
    Recette { jeu: "ac3", titre: "Assassin's Creed III Remastered", exe: "ACIII.exe" },
];

/// Mouvements remplacés : les éjections murales (« rebound … to air »), mêmes noms dans les quatre opus.
pub fn est_visee(nom: &str) -> bool { nom.starts_with("xx_h_rebound_") && nom.ends_with("_to_air") }
/// Pose debout du jeu (même nom et même identifiant dans les quatre opus), pour corriger les cuisses.
pub const POSE_JEU: &str = "xx_h_wait_hipm_footl";
/// Pose debout de Mirage (squelette des animations de Puppet Native) : DataPC.forge, par identifiant.
pub const POSE_MIRAGE: (&str, u64) = ("DataPC.forge", 0xaf70ff2107);
/// Os corrigés par l'écart entre les deux poses debout.
pub const OS_CORRIGES: [&str; 2] = ["LeftUpLeg", "RightUpLeg"];

/// Dossiers où chercher les jeux : Ubisoft Connect (registre et dossier par défaut), Steam.
fn racines() -> Vec<PathBuf> {
    let mut r: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for cle in [r"HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs", r"HKLM\SOFTWARE\Ubisoft\Launcher\Installs"] {
            if let Ok(o) = crate::commande("reg").args(["query", cle, "/s", "/v", "InstallDir"]).output() {
                for l in String::from_utf8_lossy(&o.stdout).lines() {
                    if let Some(p) = l.split("REG_SZ").nth(1) { r.push(PathBuf::from(p.trim())); }
                }
            }
        }
        if let Ok(o) = crate::commande("reg").args(["query", r"HKLM\SOFTWARE\WOW6432Node\Ubisoft\Launcher", "/v", "InstallDir"]).output() {
            for l in String::from_utf8_lossy(&o.stdout).lines() {
                if let Some(p) = l.split("REG_SZ").nth(1) { r.push(Path::new(p.trim()).join("games")); }
            }
        }
        r.push(PathBuf::from(r"C:\Program Files (x86)\Ubisoft\Ubisoft Game Launcher\games"));
        let steam = PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps");
        r.push(steam.join("common"));
        // Autres bibliothèques Steam : lignes « "path" "D:\\SteamLibrary" » de libraryfolders.vdf.
        if let Ok(t) = fs::read_to_string(steam.join("libraryfolders.vdf")) {
            for l in t.lines() {
                let c: Vec<&str> = l.split('"').collect();
                if c.len() >= 4 && c[1] == "path" { r.push(Path::new(&c[3].replace("\\\\", "\\")).join("steamapps").join("common")); }
            }
        }
    }
    r
}

/// Dossier d'un jeu dont l'exécutable est `exe`, parmi les dossiers connus (et leurs sous-dossiers directs).
pub fn trouver(exe: &str) -> Option<PathBuf> {
    for r in racines() {
        if r.join(exe).is_file() { return Some(r); }
        let Ok(d) = fs::read_dir(&r) else { continue };
        for e in d.flatten() {
            let p = e.path();
            if p.join(exe).is_file() { return Some(p); }
        }
    }
    None
}

/// Jeux installés que le mode tout-en-un sait traiter, avec leur dossier.
pub fn jeux_installes() -> Vec<(&'static Recette, PathBuf)> {
    RECETTES.iter().filter_map(|r| trouver(r.exe).map(|d| (r, d))).collect()
}

/// Tous les jeux connus du moteur trouvés sur ce PC (nom `--jeu`, dossier), d'après leur exécutable.
pub fn tous_les_jeux() -> Vec<(&'static str, PathBuf)> {
    jeux::JEUX.iter().filter_map(|n| {
        let j = jeux::choisir(Some(n), None).ok()?;
        trouver(&format!("{}.exe", j.processus())).map(|d| (*n, d))
    }).collect()
}

pub fn recette(jeu: &str) -> Res<&'static Recette> {
    RECETTES.iter().find(|r| r.jeu == jeu).ok_or_else(|| format!("jeu non pris en charge par le mode tout-en-un : {jeu}"))
}

/// Dossier de travail du mode tout-en-un pour un jeu.
pub fn dossier_travail(jeu: &str) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("AC Animations").join(jeu)
}

/// Règles de transposition propres au jeu.
fn regles(j: &dyn Jeu, dossier: &Path) -> Res<Regles> {
    Ok(match j.nom() {
        // AC1 : codec = famille × 4 + mode des temps ; pas de masque, pas de renvoi.
        "ac1" => Regles { mode: |c| (c & 3) as u8, masque_mi_echelle: false, famille_fe: None },
        // AC III : renvois vers la réserve commune ; seuls ceux qui désignent une rotation sont convertis.
        "ac3" => {
            let f: HashMap<u32, u8> = jeux::ac3::reserve::familles(dossier)?;
            println!("réserve des pistes partagées : {} pistes", f.len());
            Regles { mode: |c| (c % 3) as u8, masque_mi_echelle: true, famille_fe: Some(Box::new(move |v| f.get(&v).copied())) }
        }
        // Brotherhood, Revelations : renvois gardés tels quels (leur réserve n'est pas encore étudiée).
        _ => Regles { mode: |c| (c % 3) as u8, masque_mi_echelle: false, famille_fe: None },
    })
}

/// Pose debout de Mirage, lue dans le Mirage du joueur s'il est installé.
fn pose_mirage() -> Option<serde_json::Value> {
    let dossier = trouver("ACMirage.exe")?;
    let j = jeux::choisir(Some("mirage"), None).ok()?;
    let mut a = j.ouvrir(&dossier.join(POSE_MIRAGE.0)).ok()?;
    let rang = a.rang_de(POSE_MIRAGE.1)?;
    Some(j.decoder(a.ressource(rang, true).ok()?).ok()?.document())
}

/// Pose l'animation `source` (JSON AC-Animations/1, squelette de Mirage) sur les éjections du jeu.
pub fn installer(jeu: &str, dossier: &Path, source: &Path) -> Res<()> {
    let r = recette(jeu)?;
    let j = jeux::choisir(Some(r.jeu), None)?;
    if travail::jeu_ouvert(&*j) { return Err(format!("{} est ouvert : ferme le jeu, puis recommence", r.titre)); }
    let src = lire_json(source)?;
    if src["Format"] != "AC-Animations/1" { return Err(format!("{} n'est pas une animation AC-Animations/1", source.display())); }
    let t = dossier_travail(r.jeu);
    fs::create_dir_all(&t).map_err(|e| format!("{} : {e}", t.display()))?;
    println!("== {} ({})", r.titre, dossier.display());

    if t.join("jeu.json").exists() {
        println!("-- remise d'origine de l'installation précédente");
        travail::retablir(&*j, dossier, &t)?;
    }
    if !t.join("index.tsv").exists() {
        println!("-- lecture des fichiers du jeu (une seule fois, quelques minutes)");
        travail::indexer(&*j, dossier, &t, false)?;
    }
    let index = lire_index(&t)?;
    let mut visees: Vec<String> = index.iter().filter(|l| est_visee(&l.nom)).map(|l| l.nom.clone()).collect();
    visees.sort();
    visees.dedup();
    if visees.is_empty() { return Err("aucune éjection trouvée dans le jeu".into()); }
    println!("-- extraction de {} éjections", visees.len());
    let mut demandes = visees.clone();
    demandes.push(POSE_JEU.into());
    travail::extraire(&*j, dossier, &t, &demandes)?;

    println!("-- transposition de « {} »", src["Name"].as_str().unwrap_or("?"));
    let squelette = j.squelette(dossier)?;
    let ids: HashMap<String, String> = squelette["Os"].as_array().into_iter().flatten()
        .filter_map(|o| Some((o["Nom"].as_str()?.to_string(), o["Id"].to_string().trim_matches('"').to_string()))).collect();
    let reference = ids.get("Reference").cloned().ok_or("os « Reference » absent du squelette du jeu")?;
    let corriges: Vec<String> = OS_CORRIGES.iter().filter_map(|n| ids.get(*n).cloned()).collect();
    let pose_jeu = lire_json(&t.join("animations").join(format!("{}.json", nom_fichier(POSE_JEU, 0))))?;
    let corr = match pose_mirage() {
        Some(m) => { println!("pose debout de Mirage trouvée : cuisses corrigées"); transposer::corrections(&m, &pose_jeu, &corriges) }
        None => { println!("ATTENTION : Mirage n'est pas installé, les cuisses ne sont pas corrigées (jambes moins justes)"); HashMap::new() }
    };
    let regles = regles(&*j, dossier)?;
    for nom in &visees {
        let chemin = t.join("animations").join(format!("{}.json", nom_fichier(nom, 0)));
        let (doc, b) = transposer::transposer(&src, &lire_json(&chemin)?, &reference, &corr, &regles).map_err(|e| format!("{nom} : {e}"))?;
        fs::write(&chemin, serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        println!("{nom} : {} pistes animées, {} renvois convertis", b.en_clair, b.fe_convertis);
    }

    println!("-- pose dans le jeu (l'original est sauvegardé)");
    travail::replacer(&*j, dossier, &t, &visees)?;
    println!("TERMINÉ : {} éjections remplacées. Tu peux lancer le jeu.", visees.len());
    Ok(())
}

/// Remet le jeu tel qu'il était avant la première installation.
pub fn retirer(jeu: &str, dossier: &Path) -> Res<()> {
    let r = recette(jeu)?;
    let j = jeux::choisir(Some(r.jeu), None)?;
    let t = dossier_travail(r.jeu);
    if !t.join("jeu.json").exists() { println!("TERMINÉ : rien à retirer, {} est d'origine.", r.titre); return Ok(()); }
    travail::retablir(&*j, dossier, &t)?;
    println!("TERMINÉ : {} est remis d'origine.", r.titre);
    Ok(())
}
