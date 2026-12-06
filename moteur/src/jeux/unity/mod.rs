//! Assassin's Creed Unity (PC).
//!
//! - entrée : .forge à blocs LZO1X (forge.rs) ; une entrée regroupe des milliers de ressources ;
//!   animations au format de Mirage avec une autre table des os (mirage/anim.rs, variante Unity) ;
//!   squelette d'Arno ACU_BaseSkeleton_Male (squelette.rs) ;
//! - sortie : l'entrée de DataPC.forge qui contient l'animation, réécrite et posée dans
//!   DataPC_patch_01.forge (ecrire.rs). Seules les animations de DataPC.forge sont prises en charge.
pub mod ecrire;
pub mod forge;
pub mod lzo;
pub mod squelette;

use super::{Animation, Archive, Jeu};
use crate::Res;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Unity;

impl Archive for forge::Forge {
    fn nombre(&self) -> usize { self.ressources.len() }
    fn identifiant(&self, rang: usize) -> u64 { self.ressources[rang].identifiant }
    fn ressource(&mut self, rang: usize, _complete: bool) -> Res<Vec<u8>> { forge::Forge::ressource(self, rang) }
}

impl Jeu for Unity {
    fn nom(&self) -> &'static str { "unity" }
    fn processus(&self) -> &'static str { "ACU" }

    fn archives(&self, dossier: &Path, _avec_mods: bool) -> Res<Vec<PathBuf>> { super::fichiers(dossier, "forge", &[]) }
    fn priorite(&self, fichier: &str) -> u32 { super::rang_patch(fichier) }
    fn ouvrir(&self, chemin: &Path) -> Res<Box<dyn Archive>> { Ok(Box::new(forge::Forge::ouvrir(chemin)?)) }
    fn animation(&self, debut: &[u8]) -> Option<String> {
        // Même identifiant de type que Mirage (classe « Animation » d'Anvil).
        super::mirage::forge::type_et_nom(debut).filter(|(t, _)| *t == super::mirage::forge::TYPE_ANIMATION).map(|(_, n)| n)
    }
    fn decoder(&self, ressource: Vec<u8>) -> Res<Box<dyn Animation>> { Ok(Box::new(super::mirage::anim::parse_variante(ressource, super::mirage::anim::Variante::Unity)?)) }
    fn squelette(&self, dossier: &Path) -> Res<Value> {
        let mut f = forge::Forge::ouvrir(&dossier.join(squelette::FORGE))?;
        let rang = f.ressources.iter().position(|r| r.identifiant == squelette::IDENTIFIANT).ok_or("squelette d'Arno absent du .forge")?;
        squelette::document(&f.ressource(rang)?)
    }

    /// Patch d'Ubisoft lu par-dessus DataPC.forge : on y ajoute les entrées modifiées (voir ecrire.rs).
    fn fichier_patch(&self) -> &'static str { "DataPC_patch_01.forge" }
    fn fabriquer_patch(&self, dossier: &Path, anims: &[(u64, Vec<u8>)]) -> Res<Vec<u8>> {
        let mut base = forge::Forge::ouvrir(&dossier.join("DataPC.forge"))?;
        // Regroupe les animations par entrée de DataPC.forge.
        let mut par_entree: std::collections::BTreeMap<usize, HashMap<u64, Vec<u8>>> = Default::default();
        for (id, r) in anims {
            let res = base.ressources.iter().find(|x| x.identifiant == *id)
                .ok_or_else(|| format!("{id:#x} : pas dans DataPC.forge (seules ses animations sont prises en charge pour l'instant)"))?;
            par_entree.entry(res.entree).or_default().insert(*id, r.clone());
        }
        let mut ajouts = vec![];
        for (e, nouvelles) in &par_entree {
            let octets = ecrire::remplacer_dans_entree(&base.brut(*e)?, nouvelles)?;
            // Relecture : chaque ressource modifiée doit s'y retrouver à l'identique.
            let blocs = forge::blocs(&octets, usize::MAX)?;
            let liste = forge::fiche(&blocs[0]).ok_or("relecture : fiche illisible")?;
            let mut o = 0;
            for (id, n) in liste {
                if let Some(r) = nouvelles.get(&id) { if blocs[1].get(o..o + n) != Some(&r[..]) { return Err(format!("relecture différente pour {id:#x}")); } }
                o += n;
            }
            if o != blocs[1].len() { return Err("relecture : taille des données incohérente".into()); }
            ajouts.push(ecrire::Entree { id: base.entrees[*e].identifiant, octets, meta: base.fiche_meta(*e)? });
        }
        let patch = std::fs::read(dossier.join(self.fichier_patch())).map_err(|e| format!("{} : {e}", self.fichier_patch()))?;
        let (origine, dossiers) = ecrire::entrees_d_origine(&patch)?;
        Ok(ecrire::fabriquer(&patch, &dossiers, origine, ajouts))
    }
}
