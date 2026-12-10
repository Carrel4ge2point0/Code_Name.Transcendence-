//! Assassin's Creed Origins (PC). Même famille de .forge que Valhalla (blocs Oodle, noms en clair) :
//!
//! - entrée : .forge lus par mirage/forge.rs ; animations au format de Mirage avec la table des os d'Unity
//!   et un bloc de longueur variable avant les pistes (mirage/anim.rs, variante Origins) ;
//! - sortie : sans fichier de patch ; l'animation est remplacée dans le paquet d'animations de DataPC.forge
//!   (entrée 0x1617558142, 13 959 objets), où le jeu la lit, et dans son entrée séparée de dlc_14.
//!   Validé en jeu le 6 déc. 2026 : les 5 ACE_Climb_Idle (arrêt en escalade) modifiés s'affichent.
//!   Remplacer seulement l'entrée de dlc_14 ne change rien en jeu.
//!
//! Pour savoir quelle animation le jeu joue vraiment : traceur des lecteurs en ACOrigins+6F626A (débogueur
//! VEH de Cheat Engine, l'autre est refusé), identifiant en [lecteur+58]. Le nom ne suffit pas : à l'arrêt
//! en escalade le jeu joue les ACE_Climb_Idle_*, jamais xx_Climbing_Climb_Idle.
use super::mirage::{anim, forge, paquet, squelette as sq_mirage};
use super::{Animation, Archive, Jeu};
use crate::Res;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Origins;

/// Squelettes de base : (.forge, entrée qui le contient, nom de l'objet). Ils sont rangés à l'intérieur
/// d'entrées (personnages, tenues), retrouvés par leur type et leur nom ; les copies sont identiques.
/// Fichiers réécrits : DataPC.forge pour son paquet d'animations, dlc_14 pour les entrées séparées.
const ANNEXES: &[&str] = &["DataPC.forge", "dlc_14/DataPC_14_dlc.forge"];
/// Paquet d'animations où le jeu prend celles du joueur (13 959 objets, dans DataPC.forge), trouvé le 6 déc. 2026
/// avec `acanim-extraire paquets` : remplacer seulement l'entrée séparée de dlc_14 ne change rien en jeu.
const PAQUETS: &[u64] = &[0x1617558142];

const HOMME: (&str, u64, &str) = ("DataPC.forge", 0x28c6c1ee, "ACE_BaseSkeleton_Male");
const FEMME: (&str, u64, &str) = ("DataPC_TitleScreen.forge", 0x4cce447f, "ACE_BaseSkeleton_Female");

fn lire_squelette(dossier: &Path, (fichier, entree, nom): (&str, u64, &str)) -> Res<Value> {
    let mut f = forge::Forge::ouvrir(&dossier.join(fichier))?;
    let rang = f.entrees.iter().position(|e| e.identifiant == entree).ok_or_else(|| format!("entrée du squelette absente de {fichier}"))?;
    let b = f.ressource(rang, usize::MAX)?;
    let motif = sq_mirage::TYPE_SQUELETTE.to_le_bytes();
    let p = (0..b.len().saturating_sub(12 + nom.len()))
        .find(|&p| b[p..p + 4] == motif && b[p + 8..p + 12] == (nom.len() as u32).to_le_bytes() && &b[p + 12..p + 12 + nom.len()] == nom.as_bytes())
        .ok_or_else(|| format!("{nom} introuvable dans son entrée"))?;
    let taille = u32::from_le_bytes(b[p + 4..p + 8].try_into().unwrap()) as usize;
    let sk = b.get(p..p + 8 + taille).ok_or("squelette tronqué")?;
    let mut doc = sq_mirage::document_avec(sk, 32, 48, nom)?;
    doc["Jeu"] = "origins".into();
    Ok(doc)
}

impl Jeu for Origins {
    fn nom(&self) -> &'static str { "origins" }
    fn processus(&self) -> &'static str { "ACOrigins" }

    /// Archives du dossier du jeu et des DLC (sous-dossiers dlc_*) : la plupart des animations du joueur sont
    /// dans dlc_14 (index du 6 déc. 2026).
    fn archives(&self, dossier: &Path, _avec_mods: bool) -> Res<Vec<PathBuf>> {
        let mut v = super::fichiers(dossier, "forge", &[])?;
        let mut dlc: Vec<PathBuf> = std::fs::read_dir(dossier).map_err(|e| e.to_string())?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("dlc_")))
            .collect();
        dlc.sort();
        for d in dlc { if let Ok(f) = super::fichiers(&d, "forge", &[]) { v.extend(f); } }
        Ok(v)
    }
    fn priorite(&self, fichier: &str) -> u32 { super::rang_patch(fichier) }
    fn ouvrir(&self, chemin: &Path) -> Res<Box<dyn Archive>> { Ok(Box::new(forge::Forge::ouvrir(chemin)?)) }
    fn animation(&self, debut: &[u8]) -> Option<String> {
        forge::type_et_nom(debut).filter(|(t, _)| *t == forge::TYPE_ANIMATION).map(|(_, n)| n)
    }
    fn decoder(&self, ressource: Vec<u8>) -> Res<Box<dyn Animation>> { Ok(Box::new(anim::parse_variante(ressource, anim::Variante::Origins)?)) }
    /// ACE_BaseSkeleton_Male (56 os, mêmes identifiants et même pose que Mirage), celui de Bayek.
    fn squelette(&self, dossier: &Path) -> Res<Value> { lire_squelette(dossier, HOMME) }
    fn variantes_squelette(&self) -> &'static [&'static str] { &["femme"] }
    /// « femme » : ACE_BaseSkeleton_Female (Aya, PNJ femmes) : mêmes 56 os, autres proportions.
    fn squelette_variante(&self, dossier: &Path, variante: &str) -> Res<Value> {
        match variante {
            "femme" => lire_squelette(dossier, FEMME),
            "homme" => lire_squelette(dossier, HOMME),
            _ => Err(format!("squelette « {variante} » inconnu pour Origins (au choix : homme, femme)")),
        }
    }

    /// Pas de fichier de patch à part : les animations sont remplacées dans le .forge qui les contient
    /// (annexes), comme les mods Origins réempaquetés avec AnvilToolkit.
    fn fichier_patch(&self) -> &'static str { "" }
    /// Ne fabrique rien : vérifie seulement que chaque animation est dans une annexe prise en charge.
    fn fabriquer_patch(&self, dossier: &Path, anims: &[(u64, Vec<u8>)]) -> Res<Vec<u8>> {
        let mut manquantes: Vec<u64> = anims.iter().map(|(id, _)| *id).collect();
        for a in ANNEXES {
            let f = forge::Forge::ouvrir(&dossier.join(a))?;
            manquantes.retain(|id| !f.entrees.iter().any(|e| e.identifiant == *id));
        }
        if !manquantes.is_empty() {
            return Err(format!("Origins : seules les animations de {} sont prises en charge pour l'instant ; hors de ce fichier : {}",
                ANNEXES.join(", "), manquantes.iter().map(|i| format!("{i:#x}")).collect::<Vec<_>>().join(", ")));
        }
        Ok(vec![])
    }
    fn annexes(&self) -> &'static [&'static str] { ANNEXES }
    /// L'entrée de chaque animation est réécrite en blocs stockés, ajoutée en fin de fichier, et la table
    /// pointe dessus (mirage/paquet.rs, la méthode des vaults de Valhalla), dans le paquet et dans dlc_14.
    fn fabriquer_annexe(&self, origine: &[u8], anims: &[(u64, Vec<u8>)]) -> Res<Option<Vec<u8>>> {
        let mut ids: Vec<u64> = anims.iter().map(|(id, _)| *id).collect();
        ids.extend_from_slice(PAQUETS);
        let (f, faits) = paquet::remplacer_dans_forge(origine, &ids, anims)?;
        if faits.is_empty() { return Ok(None); }
        println!("  {} animation(s) remplacée(s)", faits.len());
        Ok(Some(f))
    }
}
