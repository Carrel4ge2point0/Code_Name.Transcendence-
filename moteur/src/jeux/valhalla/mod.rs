//! Assassin's Creed Valhalla (PC). Même moteur que Mirage (Mirage en est issu) :
//!
//! - entrée : mêmes .forge à blocs Oodle et même format d'animation (mirage/forge.rs, mirage/anim.rs) ;
//!   différence : les noms des ressources sont chiffrés (bit 0x40000000 de la longueur, blocs de 16 octets) ;
//!   on les remplace par une étiquette `chiffre_…` et on retrouve les vrais noms par les identifiants
//!   communs avec Mirage (voir docs) ;
//! - sortie : comme Mirage, un .forge de patch lu après les archives du jeu ; en plus, les vaults sont
//!   remplacés dans le paquet ACK_Main_DEV de deux patchs du jeu (voir mirage/paquet.rs), car le jeu les y lit.
use super::mirage::{anim, ecrire, forge, paquet, squelette as sq_mirage};
use super::{Animation, Archive, Jeu};
use crate::Res;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Valhalla;

/// Comme Mirage : validé en jeu le 5 déc. 2026 (les passements StepOn de DataPC.forge sont bien remplacés).
const FICHIER_PATCH: &str = "DataPC_extra_patch_02.forge";
const MODELE: &str = "DataPC_extra_DX12.forge";
const MODS: &[&str] = &["DataPC_extra_patch_02.forge"];
/// Paquets d'animations où le jeu prend ses vaults (ACK_Main_DEV), et les fichiers où on les remplace.
/// Validé en jeu le 6 déc. 2026 avec ces deux fichiers (14 vaults R&A) ; d'autres copies du paquet
/// existent (DataPC.forge, autres DLC) mais n'ont pas été nécessaires.
const PAQUETS: &[u64] = &[0x7907f4fdbe];
const ANNEXES: &[&str] = &["DataPC_patch_01.forge", "DataPC_148_dlc_patch_01.forge"];
/// Squelette du joueur : à confirmer (voir squelette()).
const SQUELETTE_FORGE: &str = "DataPC.forge";
const SQUELETTE_ID: u64 = sq_mirage::IDENTIFIANT;

impl Jeu for Valhalla {
    fn nom(&self) -> &'static str { "valhalla" }
    fn processus(&self) -> &'static str { "ACValhalla" }

    /// Archives du dossier du jeu, plus celles des DLC (sous-dossiers dlc_*) : le vault que le jeu joue
    /// au passage d'un obstacle bas est dans dlc_211 (relevé du traceur, 5 déc. 2026).
    fn archives(&self, dossier: &Path, avec_mods: bool) -> Res<Vec<PathBuf>> {
        let mut v = super::fichiers(dossier, "forge", if avec_mods { &[] } else { MODS })?;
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
    fn decoder(&self, ressource: Vec<u8>) -> Res<Box<dyn Animation>> { Ok(Box::new(anim::parse(ressource)?)) }
    fn squelette(&self, dossier: &Path) -> Res<Value> {
        let mut f = forge::Forge::ouvrir(&dossier.join(SQUELETTE_FORGE))?;
        let rang = f.entrees.iter().position(|e| e.identifiant == SQUELETTE_ID).ok_or("squelette absent du .forge")?;
        let mut doc = sq_mirage::document(&f.ressource(rang, usize::MAX)?)?;
        doc["Jeu"] = "valhalla".into();
        Ok(doc)
    }

    fn fichier_patch(&self) -> &'static str { FICHIER_PATCH }
    fn fabriquer_patch(&self, dossier: &Path, anims: &[(u64, Vec<u8>)]) -> Res<Vec<u8>> {
        let modele = std::fs::read(dossier.join(MODELE)).map_err(|e| format!("{MODELE} : {e}"))?;
        let f = ecrire::fabriquer(&modele, anims)?;
        for (id, r) in anims { if ecrire::relire(&f, *id)? != *r { return Err(format!("relecture différente pour {id:#x}")); } }
        Ok(f)
    }
    fn annexes(&self) -> &'static [&'static str] { ANNEXES }
    fn fabriquer_annexe(&self, origine: &[u8], anims: &[(u64, Vec<u8>)]) -> Res<Option<Vec<u8>>> {
        let (f, faits) = paquet::remplacer_dans_forge(origine, PAQUETS, anims)?;
        if faits.is_empty() { return Ok(None); }
        println!("  paquet : {} animation(s) remplacée(s)", faits.len());
        Ok(Some(f))
    }
}
