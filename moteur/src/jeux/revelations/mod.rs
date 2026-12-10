//! Assassin's Creed Revelations et Brotherhood (PC). Moteur Anvil de la génération AC2, mêmes formats :
//!
//! - entrée : .forge version 25, blocs LZO2A, une entrée = un paquet de milliers d'objets (forge.rs) ;
//!   les objets ont les mêmes codes de type que Mirage (animation 0fa3067f, squelette 24aecb7c),
//!   leurs identifiants tiennent sur 32 bits ;
//! - animations : pistes de Mirage mêlées d'éléments `fe` constants, table des os à identifiants 32 bits
//!   (mirage/anim.rs, variante Revelations) ;
//! - squelette : « Human Body » d'Ezio (squelette.rs) ;
//! - sortie : les paquets qui contiennent l'animation sont réécrits dans leur forge (ecrire.rs).
pub mod ecrire;
pub mod forge;
pub mod lzo2a;
pub mod squelette;

use super::{Animation, Archive, Jeu};
use crate::Res;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Un jeu de la génération AC2. Seuls changent le nom, le processus et l'emplacement du squelette du joueur.
pub struct Revelations {
    pub nom: &'static str,
    pub processus: &'static str,
    /// Forge et identifiant du « Human Body » d'Ezio.
    pub squelette: (&'static str, u64),
    /// Forges réécrits par le replaceur (vide : sortie pas encore prise en charge).
    pub annexes: &'static [&'static str],
}

/// Revelations : « Human Body » d'Ezio (75 os), paquet _CC_U_EzioAuditore_Ottoman de DataPC.forge.
pub const REVELATIONS: Revelations = Revelations { nom: "revelations", processus: "ACRSP", squelette: ("DataPC.forge", 0x1a02db99), annexes: &["DataPC.forge"] };
/// AC1 : index des paquets à fiches de 8 octets (forge.rs), squelette « UCMA_Altair » ; les animations de parkour
/// (éjections comprises) sont dans DataPC.forge, en un seul exemplaire.
pub const AC1: Revelations = Revelations { nom: "ac1", processus: "AssassinsCreed_Dx10", squelette: ("DataPC.forge", 0x29323a8), annexes: &["DataPC.forge"] };
/// Brotherhood : même squelette, au même endroit. Les animations d'Ezio sont dans les paquets de ses tenues, dans DataPC.forge.
pub const BROTHERHOOD: Revelations = Revelations { nom: "brotherhood", processus: "ACBSP", squelette: ("DataPC.forge", 0x1a02db99), annexes: &["DataPC.forge"] };

impl Archive for forge::Forge {
    fn nombre(&self) -> usize { self.ressources.len() }
    fn identifiant(&self, rang: usize) -> u64 { self.ressources[rang].identifiant }
    fn ressource(&mut self, rang: usize, _complete: bool) -> Res<Vec<u8>> { forge::Forge::ressource(self, rang) }
}

impl Jeu for Revelations {
    fn nom(&self) -> &'static str { self.nom }
    fn processus(&self) -> &'static str { self.processus }

    fn archives(&self, dossier: &Path, _avec_mods: bool) -> Res<Vec<PathBuf>> { super::fichiers(dossier, "forge", &[]) }
    fn ouvrir(&self, chemin: &Path) -> Res<Box<dyn Archive>> { Ok(Box::new(forge::Forge::ouvrir(chemin)?)) }
    fn animation(&self, debut: &[u8]) -> Option<String> {
        super::mirage::forge::type_et_nom(debut).filter(|(t, _)| *t == super::mirage::forge::TYPE_ANIMATION).map(|(_, n)| n)
    }
    fn decoder(&self, ressource: Vec<u8>) -> Res<Box<dyn Animation>> {
        let v = if self.nom == "ac1" { super::mirage::anim::Variante::Ac1 } else { super::mirage::anim::Variante::Revelations };
        Ok(Box::new(super::mirage::anim::parse_variante(ressource, v)?))
    }
    fn squelette(&self, dossier: &Path) -> Res<Value> {
        let (nom, id) = self.squelette;
        let mut f = forge::Forge::ouvrir(&dossier.join(nom))?;
        let rang = f.ressources.iter().position(|r| r.identifiant == id).ok_or_else(|| format!("squelette d'Ezio absent de {nom}"))?;
        squelette::document(&f.ressource(rang)?, self.nom)
    }

    /// Pas de fichier de patch à part : tout passe par les annexes (forges réécrits).
    fn fichier_patch(&self) -> &'static str { "" }
    /// Ne fabrique rien : vérifie seulement que chaque animation est dans une annexe.
    fn fabriquer_patch(&self, dossier: &Path, anims: &[(u64, Vec<u8>)]) -> Res<Vec<u8>> {
        if self.annexes.is_empty() { return Err(format!("{} : la sortie n'est pas encore prise en charge", self.nom)); }
        let mut manquantes: Vec<u64> = anims.iter().map(|(i, _)| *i).collect();
        for a in self.annexes {
            let f = forge::Forge::ouvrir(&dossier.join(a))?;
            manquantes.retain(|i| !f.ressources.iter().any(|r| r.identifiant == *i));
        }
        if !manquantes.is_empty() {
            return Err(format!("animation(s) absente(s) de {} : {}", self.annexes.join(", "),
                manquantes.iter().map(|i| format!("{i:#x}")).collect::<Vec<_>>().join(", ")));
        }
        Ok(vec![])
    }
    fn annexes(&self) -> &'static [&'static str] { self.annexes }
    fn fabriquer_annexe(&self, origine: &[u8], anims: &[(u64, Vec<u8>)]) -> Res<Option<Vec<u8>>> {
        let (f, faits) = ecrire::remplacer(origine, anims)?;
        if faits.is_empty() { return Ok(None); }
        println!("  {} remplacement(s)", faits.len());
        Ok(Some(f))
    }
}

#[cfg(test)]
mod tests {
    use super::lzo2a;
    #[test]
    fn lzo2a_litteraux_et_copies() {
        // Construit à la main : 'a' (littéral), 'b' (littéral), petite copie de 3 octets à distance 2, fin.
        // bits (poids faible d'abord) : 0 0 1 0 [01] puis grande copie de fin : 1 1, t = 0x20 (n=1), dist 0.
        // octet de bits 1 : 0,0,1,0,1,0,1,1 = 0b11010100 ; données : 'a','b', 1 (dist-1), 0x20, 0x00.
        let src = [0b1101_0100u8, b'a', b'b', 1, 0x20, 0x00];
        assert_eq!(lzo2a::decompresser(&src, 5).unwrap(), b"ababa");
    }
}
