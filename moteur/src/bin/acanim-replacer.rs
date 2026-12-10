//! acanim-replacer — module de replacement d'AC Animations.
//! Réencode les JSON modifiés dans le moule de l'animation d'origine et les pose dans le jeu, jeu fermé,
//! dans le fichier patch du jeu (Mirage : DataPC_extra_patch_02.forge ; le jeu y prend les animations à la
//! place des siennes, par identifiant). Le jeu vient du manifeste du dossier de travail (ou de `--jeu`).
//! Ce fichier ne connaît aucun format de jeu : il passe par le trait `Jeu`.
//!
//!   acanim-replacer replacer DOSSIER_JEU DOSSIER_TRAVAIL NOM|FICHIER.json...  (ajoute ces animations au fichier et le pose)
//!   acanim-replacer vider    DOSSIER_JEU DOSSIER_TRAVAIL         (retire toutes nos animations du jeu)
//!   acanim-replacer retablir DOSSIER_JEU DOSSIER_TRAVAIL         (remet le jeu comme avant le premier replacer)
//!
//! Certains jeux ont aussi des fichiers annexes (Valhalla : paquets d'animations dans deux patchs du jeu) :
//! sauvegardés au premier replacer, reconstruits à chaque replacer, remis par vider et retablir.
use acanim::jeux;
use acanim::travail::{replacer, retablir, vider};
use acanim::Res;
use std::path::Path;

fn run() -> Res<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let demande = jeux::option_jeu(&mut a)?;
    let p = |i: usize| Path::new(&a[i]).to_path_buf();
    let j = |travail: &Path| jeux::choisir(demande.as_deref(), Some(travail));
    match a.first().map(String::as_str) {
        Some("replacer") if a.len() >= 4 => replacer(&*j(&p(2))?, &p(1), &p(2), &a[3..]),
        Some("retablir") if a.len() == 3 => retablir(&*j(&p(2))?, &p(1), &p(2)),
        Some("vider") if a.len() == 3 => vider(&*j(&p(2))?, &p(1), &p(2)),
        _ => Err("Usage (option --jeu mirage|origins|unity|valhalla) :\n  acanim-replacer replacer DOSSIER_JEU DOSSIER_TRAVAIL NOM...\n  acanim-replacer vider    DOSSIER_JEU DOSSIER_TRAVAIL\n  acanim-replacer retablir DOSSIER_JEU DOSSIER_TRAVAIL".into()),
    }
}

fn main() { acanim::terminer(run()); }
