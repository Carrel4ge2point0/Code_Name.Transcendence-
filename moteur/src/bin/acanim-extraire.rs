//! acanim-extraire — module d'extraction d'AC Animations.
//! Lit les .forge du jeu (jamais en écriture) et dépose les animations en JSON dans un dossier de travail.
//!
//!   acanim-extraire indexer   DOSSIER_JEU DOSSIER_TRAVAIL [--avec-mods]
//!   acanim-extraire chercher  DOSSIER_TRAVAIL MOTIF
//!   acanim-extraire extraire  DOSSIER_JEU DOSSIER_TRAVAIL NOM|0xID...
//!   acanim-extraire squelette DOSSIER_JEU DOSSIER_TRAVAIL [VARIANTE]   (Origins : femme)
//!   acanim-extraire dossiers                              (dossier de chaque jeu installé)
//!   acanim-extraire mesurer   DOSSIER_JEU DOSSIER_TRAVAIL   (part des animations décodées, sans rien écrire)
//!   acanim-extraire copier-type ARCHIVE TYPE DOSSIER        (copie brute des ressources d'un type : pour étudier un format)
//!   acanim-extraire inventaire ARCHIVE                     (types de ressources : nombre, octets, un nom ; pour brancher un jeu)
//!
//! Option `--jeu NOM` (mirage par défaut, ou celui du dossier de travail) : voir `jeux/mod.rs`.
//! Ce fichier ne connaît aucun format de jeu : il passe par le trait `Jeu`.
use acanim::jeux::{self, Jeu};
use acanim::travail::{exporter_squelette, extraire, indexer};
use acanim::{lire_index, Ligne, Res};
use std::collections::BTreeMap;
use std::fs;
use std::panic::AssertUnwindSafe;
use std::path::Path;

fn chercher(travail: &Path, motif: &str) -> Res<()> {
    let m = motif.to_lowercase();
    let mut n = 0;
    for l in lire_index(travail)? {
        if l.nom.to_lowercase().contains(&m) { println!("{:#x}\t{}\t{}", l.id, l.nom, l.forge); n += 1; }
    }
    println!("{n} résultat(s)");
    Ok(())
}

/// Essaie de décoder toutes les animations de l'index ; écrit seulement mesure.tsv (nom, état).
fn mesurer(j: &dyn Jeu, jeu: &Path, travail: &Path) -> Res<()> {
    std::panic::set_hook(Box::new(|_| {}));
    let index = lire_index(travail)?;
    let mut par_forge: BTreeMap<String, Vec<&Ligne>> = BTreeMap::new();
    for l in &index { par_forge.entry(l.forge.clone()).or_default().push(l); }
    let mut raisons: BTreeMap<String, usize> = BTreeMap::new();
    let (mut ok, mut completes) = (0usize, 0usize);
    let mut codecs: BTreeMap<(u8, bool), usize> = BTreeMap::new();
    let mut s = String::from("nom\tetat\n");
    for (fichier, lignes) in par_forge {
        let mut f = j.ouvrir(&jeu.join(&fichier))?;
        let rangs: BTreeMap<u64, usize> = (0..f.nombre()).map(|i| (f.identifiant(i), i)).collect();
        for l in lignes {
            let etat = match rangs.get(&l.id).map(|&r| f.ressource(r, true)) {
                Some(Ok(b)) => match std::panic::catch_unwind(AssertUnwindSafe(|| j.decoder(b))) {
                    Ok(Ok(m)) => {
                        let rt = std::panic::catch_unwind(AssertUnwindSafe(|| m.encoder(&m.document()).map(|b| b == m.original()).unwrap_or(false))).unwrap_or(false);
                        for (c, n) in m.non_decodees() { *codecs.entry((c, n > 1)).or_default() += 1; }
                        if rt { ok += 1; if m.pistes_decodees() == m.pistes() { completes += 1; } format!("ok {}/{}", m.pistes_decodees(), m.pistes()) }
                        else { "aller-retour différent".into() }
                    }
                    Ok(Err(e)) => e,
                    Err(_) => "plantage du décodeur".into(),
                },
                Some(Err(e)) => format!("illisible : {e}"),
                None => "absente du .forge".into(),
            };
            if !etat.starts_with("ok") {
                let r: String = etat.split(" : ").next().unwrap_or(&etat).chars().filter(|c| !c.is_ascii_digit()).collect();
                *raisons.entry(r).or_default() += 1;
            }
            s += &format!("{}\t{etat}\n", l.nom);
        }
    }
    fs::write(travail.join("mesure.tsv"), s).map_err(|e| e.to_string())?;
    println!("BILAN total={} decodees={ok} toutes_pistes={completes}", index.len());
    for (r, n) in raisons { println!("  {n}\t{r}"); }
    println!("PISTES NON DÉCODÉES (codec, plusieurs clés) :");
    for ((c, plus), n) in codecs { println!("  codec {c}\t{}\t{n}", if plus { "animée" } else { "1 clé" }); }
    Ok(())
}


/// Diagnostic pour brancher un jeu : nombre de ressources par type (4 premiers octets) dans une archive,
/// avec un exemple de nom et le nombre de blocs illisibles. N'écrit rien.
/// Copie brute des ressources d'un type (identifiant de type en hexadécimal) d'une archive, pour étudier un format.
fn copier_type(j: &dyn Jeu, archive: &Path, type_hex: &str, sortie: &Path) -> Res<()> {
    let voulu = u32::from_str_radix(type_hex.trim_start_matches("0x"), 16).map_err(|_| format!("type invalide : {type_hex}"))?;
    let mut f = j.ouvrir(archive)?;
    fs::create_dir_all(sortie).map_err(|e| e.to_string())?;
    let mut n = 0;
    for i in 0..f.nombre() {
        let Ok(d) = f.ressource(i, true) else { continue };
        if d.len() < 4 || u32::from_le_bytes(d[..4].try_into().unwrap()) != voulu { continue; }
        fs::write(sortie.join(format!("{:#x}.bin", f.identifiant(i))), &d).map_err(|e| e.to_string())?;
        n += 1;
    }
    println!("{n} ressource(s) copiée(s)");
    Ok(())
}

fn inventaire(j: &dyn Jeu, archive: &Path) -> Res<()> {
    std::panic::set_hook(Box::new(|_| {}));
    let mut f = j.ouvrir(archive)?;
    let mut types: BTreeMap<u32, (usize, String, usize)> = BTreeMap::new();
    let mut echecs: BTreeMap<String, usize> = BTreeMap::new();
    for i in 0..f.nombre() {
        match f.ressource(i, false) {
            Ok(d) if d.len() >= 12 => {
                let t = u32::from_le_bytes(d[..4].try_into().unwrap());
                let n = u32::from_le_bytes(d[8..12].try_into().unwrap()) as usize;
                let nom = d.get(12..12 + n.min(80)).map(|s| String::from_utf8_lossy(s).to_string()).unwrap_or_default();
                let e = types.entry(t).or_insert((0, nom, 0)); e.0 += 1; e.2 += d.len();
            }
            Ok(_) => *echecs.entry("trop court".into()).or_default() += 1,
            Err(e) => *echecs.entry(e).or_default() += 1,
        }
    }
    let mut v: Vec<_> = types.into_iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (t, (n, nom, o)) in v { println!("{t:08x}\t{n}\t{o}\t{nom}"); }
    for (e, n) in echecs { println!("ILLISIBLE\t{n}\t{e}"); }
    Ok(())
}

/// Cherche les paquets d'animations (entrées à index, comme ACK_Main_DEV de Valhalla) qui contiennent
/// les identifiants donnés, dans toutes les archives du jeu. N'écrit rien.
fn paquets(j: &dyn Jeu, dossier: &Path, ids: &[String]) -> Res<()> {
    std::panic::set_hook(Box::new(|_| {}));
    let ids: Vec<u64> = ids.iter().map(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).map_err(|e| format!("{s} : {e}"))).collect::<Result<_, _>>()?;
    let (mut vus, mut trouves) = (0usize, 0usize);
    for chemin in j.archives(dossier, true)? {
        let nom = chemin.strip_prefix(dossier).unwrap_or(&chemin).display().to_string();
        let Ok(mut f) = acanim::jeux::mirage::forge::Forge::ouvrir(&chemin) else { continue };
        for r in 0..f.entrees.len() {
            let Some(index) = f.index_paquet(r) else { continue };
            vus += 1;
            let dedans: Vec<String> = ids.iter().filter(|i| index.contains(i)).map(|i| format!("{i:#x}")).collect();
            if !dedans.is_empty() {
                trouves += 1;
                println!("{nom}\tpaquet {:#x}\t{} objets\tcontient {}", f.entrees[r].identifiant, index.len(), dedans.join(" "));
            }
        }
    }
    println!("BILAN paquets_lus={vus} contenant={trouves}");
    Ok(())
}

fn run() -> Res<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let demande = jeux::option_jeu(&mut a)?;
    let p = |i: usize| Path::new(&a[i]).to_path_buf();
    let j = |travail: &Path| jeux::choisir(demande.as_deref(), Some(travail));
    match a.first().map(String::as_str) {
        Some("indexer") if a.len() >= 3 => indexer(&*j(&p(2))?, &p(1), &p(2), a.iter().any(|x| x == "--avec-mods")),
        Some("chercher") if a.len() == 3 => chercher(&p(1), &a[2]),
        Some("extraire") if a.len() >= 4 => extraire(&*j(&p(2))?, &p(1), &p(2), &a[3..]),
        Some("paquets") if a.len() >= 3 => paquets(&*jeux::choisir(demande.as_deref(), None)?, &p(1), &a[2..]),
        Some("mesurer") if a.len() == 3 => mesurer(&*j(&p(2))?, &p(1), &p(2)),
        Some("inventaire") if a.len() == 2 => inventaire(&*jeux::choisir(demande.as_deref(), None)?, &p(1)),
        Some("copier-type") if a.len() == 4 => copier_type(&*jeux::choisir(demande.as_deref(), None)?, &p(1), &a[2], &p(3)),
        // Dossier d'installation de chaque jeu connu trouvé sur ce PC (une ligne « jeu<TAB>dossier » par jeu).
        Some("dossiers") if a.len() == 1 => {
            for (nom, d) in acanim::auto::tous_les_jeux() { println!("{nom}\t{}", d.display()); }
            Ok(())
        }
        Some("squelette") if a.len() == 3 || a.len() == 4 => exporter_squelette(&*j(&p(2))?, &p(1), &p(2), a.get(3).map(String::as_str)),
        _ => Err("Usage (option --jeu, voir jeux/mod.rs) :\n  acanim-extraire indexer   DOSSIER_JEU DOSSIER_TRAVAIL [--avec-mods]\n  acanim-extraire chercher  DOSSIER_TRAVAIL MOTIF\n  acanim-extraire extraire  DOSSIER_JEU DOSSIER_TRAVAIL NOM|0xID...\n  acanim-extraire squelette DOSSIER_JEU DOSSIER_TRAVAIL [VARIANTE]\n  acanim-extraire mesurer   DOSSIER_JEU DOSSIER_TRAVAIL\n  acanim-extraire paquets   DOSSIER_JEU 0xID...".into()),
    }
}

fn main() { acanim::terminer(run()); }
