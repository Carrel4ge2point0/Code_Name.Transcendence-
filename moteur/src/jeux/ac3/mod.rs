//! Assassin's Creed III Remastered (PC).
//!
//! - entrée : .forge version 27 (forge.rs) : table d'Unity, blocs de Revelations, compression LZO1X ;
//!   animations : table des os d'Unity, pistes de Revelations avec éléments `fe` (mirage/anim.rs, variante Ac3) ;
//!   squelette « Human Body » de Connor, au format d'Unity ;
//! - sortie : DataPC_DX11.forge réécrit (ecrire.rs) ; les copies des forges DLC (_6/_8/_10_dlc) ne sont pas touchées.
pub mod ecrire;
pub mod reserve;
pub mod forge;

use super::{Animation, Archive, Jeu};
use crate::Res;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub struct Ac3;

/// Squelette du personnage joué : (forge, identifiant).
const SQUELETTE: (&str, u64) = ("DataPC_DX11_extra_chr.forge", 0x1a02db99);
/// Forges réécrits par la sortie.
const ANNEXES: &[&str] = &["DataPC_DX11.forge"];

impl Archive for forge::Forge {
    fn nombre(&self) -> usize { self.ressources.len() }
    fn identifiant(&self, rang: usize) -> u64 { self.ressources[rang].identifiant }
    fn ressource(&mut self, rang: usize, _complete: bool) -> Res<Vec<u8>> { forge::Forge::ressource(self, rang) }
}

impl Jeu for Ac3 {
    fn nom(&self) -> &'static str { "ac3" }
    fn processus(&self) -> &'static str { "ACIII" }

    fn archives(&self, dossier: &Path, _avec_mods: bool) -> Res<Vec<PathBuf>> { super::fichiers(dossier, "forge", &[]) }
    fn priorite(&self, fichier: &str) -> u32 { super::rang_patch(fichier) }
    fn ouvrir(&self, chemin: &Path) -> Res<Box<dyn Archive>> { Ok(Box::new(forge::Forge::ouvrir(chemin)?)) }
    fn animation(&self, debut: &[u8]) -> Option<String> {
        super::mirage::forge::type_et_nom(debut).filter(|(t, _)| *t == super::mirage::forge::TYPE_ANIMATION).map(|(_, n)| n)
    }
    fn decoder(&self, ressource: Vec<u8>) -> Res<Box<dyn Animation>> {
        Ok(Box::new(super::mirage::anim::parse_variante(ressource, super::mirage::anim::Variante::Ac3)?))
    }
    /// « Human Body » (même identifiant que celui d'Ezio dans Revelations), au format d'Unity (liens sur 64 bits).
    fn squelette(&self, dossier: &Path) -> Res<Value> {
        let mut f = forge::Forge::ouvrir(&dossier.join(SQUELETTE.0))?;
        let rang = f.ressources.iter().position(|r| r.identifiant == SQUELETTE.1).ok_or_else(|| format!("squelette de Connor absent de {}", SQUELETTE.0))?;
        super::unity::squelette::document_nomme(&f.ressource(rang)?, "Human Body (Connor)")
    }

    /// Pas de fichier de patch à part : tout passe par les annexes (forges réécrits).
    fn fichier_patch(&self) -> &'static str { "" }
    /// Ne fabrique rien : vérifie seulement que chaque animation est dans une annexe.
    fn fabriquer_patch(&self, dossier: &Path, anims: &[(u64, Vec<u8>)]) -> Res<Vec<u8>> {
        let mut manquantes: Vec<u64> = anims.iter().map(|(i, _)| *i).collect();
        for a in ANNEXES {
            let f = forge::Forge::ouvrir(&dossier.join(a))?;
            manquantes.retain(|i| !f.ressources.iter().any(|r| r.identifiant == *i));
        }
        if !manquantes.is_empty() {
            return Err(format!("animation(s) absente(s) de {} : {}", ANNEXES.join(", "),
                manquantes.iter().map(|i| format!("{i:#x}")).collect::<Vec<_>>().join(", ")));
        }
        Ok(vec![])
    }
    fn annexes(&self) -> &'static [&'static str] { ANNEXES }
    fn fabriquer_annexe(&self, origine: &[u8], anims: &[(u64, Vec<u8>)]) -> Res<Option<Vec<u8>>> {
        let (f, faits) = ecrire::remplacer(origine, anims)?;
        if faits.is_empty() { return Ok(None); }
        println!("  {} remplacement(s)", faits.len());
        Ok(Some(f))
    }
}
