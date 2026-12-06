//! Assassin's Creed Mirage 1.1.1 (PC) : le jeu de référence, validé en jeu.
//!
//! - entrée : archives .forge (blocs Oodle), animations de type 0fa3067f, squelette CHR_BaseSkeleton_Human_FULL ;
//! - sortie : DataPC_extra_patch_02.forge, que le jeu lit après ses propres archives (il y prend nos
//!   animations à la place des siennes, par identifiant).
pub mod anim;
pub mod ecrire;
pub mod forge;
pub mod paquet;
pub mod squelette;

use super::{Animation, Archive, Jeu};
use crate::Res;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Mirage;

const FICHIER_PATCH: &str = "DataPC_extra_patch_02.forge";
/// .forge officiel dont on reprend l'en-tête et les entrées de service.
const MODELE: &str = "DataPC_extra_DX12.forge";
/// Fichiers de mods connus, ignorés par défaut pour indexer le jeu d'origine.
const MODS: &[&str] = &["DataPC_extra_patch_02.forge", "DataPC_extra_patch_03.forge"];

impl Archive for forge::Forge {
    fn nombre(&self) -> usize { self.entrees.len() }
    fn identifiant(&self, rang: usize) -> u64 { self.entrees[rang].identifiant }
    fn ressource(&mut self, rang: usize, complete: bool) -> Res<Vec<u8>> {
        forge::Forge::ressource(self, rang, if complete { usize::MAX } else { 1 })
    }
}

impl Animation for anim::Model {
    fn nom(&self) -> &str { &self.name }
    fn duree(&self) -> f32 { self.duration }
    fn pistes(&self) -> usize { anim::Model::pistes(self) }
    fn pistes_decodees(&self) -> usize { anim::Model::pistes_decodees(self) }
    fn non_decodees(&self) -> Vec<(u8, usize)> { self.codecs_non_decodes() }
    fn document(&self) -> Value { anim::document(self) }
    fn encoder(&self, doc: &Value) -> Res<Vec<u8>> { anim::encode(self, doc) }
    fn original(&self) -> &[u8] { &self.bytes }
}

impl Jeu for Mirage {
    fn nom(&self) -> &'static str { "mirage" }
    fn processus(&self) -> &'static str { "ACMirage" }

    fn archives(&self, dossier: &Path, avec_mods: bool) -> Res<Vec<PathBuf>> {
        super::fichiers(dossier, "forge", if avec_mods { &[] } else { MODS })
    }
    fn priorite(&self, fichier: &str) -> u32 { super::rang_patch(fichier) }
    fn ouvrir(&self, chemin: &Path) -> Res<Box<dyn Archive>> { Ok(Box::new(forge::Forge::ouvrir(chemin)?)) }
    fn animation(&self, debut: &[u8]) -> Option<String> {
        forge::type_et_nom(debut).filter(|(t, _)| *t == forge::TYPE_ANIMATION).map(|(_, n)| n)
    }
    fn decoder(&self, ressource: Vec<u8>) -> Res<Box<dyn Animation>> { Ok(Box::new(anim::parse(ressource)?)) }
    fn squelette(&self, dossier: &Path) -> Res<Value> {
        let mut f = forge::Forge::ouvrir(&dossier.join(squelette::FORGE))?;
        let rang = f.entrees.iter().position(|e| e.identifiant == squelette::IDENTIFIANT).ok_or("squelette absent du .forge")?;
        squelette::document(&f.ressource(rang, usize::MAX)?)
    }

    fn fichier_patch(&self) -> &'static str { FICHIER_PATCH }
    fn fabriquer_patch(&self, dossier: &Path, anims: &[(u64, Vec<u8>)]) -> Res<Vec<u8>> {
        let modele = std::fs::read(dossier.join(MODELE)).map_err(|e| format!("{MODELE} : {e}"))?;
        let f = ecrire::fabriquer(&modele, anims)?;
        for (id, r) in anims { if ecrire::relire(&f, *id)? != *r { return Err(format!("relecture différente pour {id:#x}")); } }
        Ok(f)
    }
}
