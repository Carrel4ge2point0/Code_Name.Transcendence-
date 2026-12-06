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
use acanim::jeux::{self, Jeu};
use acanim::{empreinte, lire_json, nom_fichier, Res};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn horodatage() -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (j, r) = (s.div_euclid(86400), s.rem_euclid(86400));
    // jours depuis 1970 -> date (algorithme de H. Hinnant)
    let z = j + 719468; let era = z.div_euclid(146097); let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1; let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let a = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{a:04}{m:02}{d:02}-{:02}{:02}{:02}", r / 3600, r / 60 % 60, r % 60)
}

fn jeu_ouvert(j: &dyn Jeu) -> bool {
    if !cfg!(windows) { return false; }
    let p = j.processus();
    std::process::Command::new("tasklist").args(["/FI", &format!("IMAGENAME eq {p}.exe"), "/NH"]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains(p)).unwrap_or(false)
}

/// Copie `source` vers `cible` et vérifie l'empreinte de la copie.
fn copier_verifie(source: &Path, cible: &Path) -> Res<String> {
    let b = fs::read(source).map_err(|e| format!("{} : {e}", source.display()))?;
    fs::copy(source, cible).map_err(|e| format!("{} : {e}", cible.display()))?;
    let (a, c) = (empreinte(&b), empreinte(&fs::read(cible).map_err(|e| e.to_string())?));
    if a != c { return Err(format!("copie différente de la source ({})", cible.display())); }
    Ok(a)
}

/// Réencode les animations demandées (JSON modifié dans le moule d'origine) et les pose dans le jeu.
/// Les animations déjà replacées restent dans le fichier : il contient toujours l'ensemble.
fn replacer(j: &dyn Jeu, jeu: &Path, travail: &Path, noms: &[String]) -> Res<()> {
    let patch = j.fichier_patch();
    if jeu_ouvert(j) { return Err("le jeu est ouvert : ferme-le avant de replacer".into()); }
    let manifeste = lire_json(&travail.join("manifeste.json"))?;
    let chemin_etat = travail.join("jeu.json");
    let mut etat: Value = lire_json(&chemin_etat).unwrap_or_else(|_| json!({"Remplacees": []}));
    let mut liste: Vec<String> = etat["Remplacees"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
    for n in noms {
        // Un chemin vers un JSON (glissé sur Replacer.bat) : il est copié dans le dossier de travail sous le nom de son animation.
        let chemin = Path::new(n);
        let b = if n.to_lowercase().ends_with(".json") && chemin.is_file() {
            let doc = lire_json(chemin)?;
            let b = nom_fichier(doc["Name"].as_str().ok_or_else(|| format!("{n} : champ Name absent"))?, 0);
            let dest = travail.join("animations").join(format!("{b}.json"));
            if fs::canonicalize(chemin).ok() != fs::canonicalize(&dest).ok() {
                fs::create_dir_all(travail.join("animations")).map_err(|e| e.to_string())?;
                fs::copy(chemin, &dest).map_err(|e| format!("{} : {e}", dest.display()))?;
            }
            b
        } else { nom_fichier(n, 0) };
        if !liste.contains(&b) { liste.push(b); }
    }
    let mut anims = vec![];
    for base in &liste {
        let e = &manifeste["Animations"][base];
        let id = e["Identifiant"].as_str().and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
            .ok_or_else(|| format!("{base} : pas encore extraite ; l'extraire d'abord avec l'extracteur (son original sert de moule)"))?;
        let moule = fs::read(travail.join(e["Moule"].as_str().unwrap_or(""))).map_err(|e| format!("{base} : moule illisible ({e})"))?;
        if empreinte(&moule) != e["Empreinte"].as_str().unwrap_or("") { return Err(format!("{base} : le moule a changé depuis l'extraction")); }
        let m = j.decoder(moule).map_err(|e| format!("{base} : {e}"))?;
        let doc = lire_json(&travail.join("animations").join(format!("{base}.json")))?;
        let bin = m.encoder(&doc).map_err(|e| format!("{base} : {e}"))?;
        println!("{base} : {} octets{}", bin.len(), if bin == m.original() { " (identique à l'original)" } else { "" });
        anims.push((id, bin));
    }
    let forge = j.fabriquer_patch(jeu, &anims)?;
    if patch.is_empty() {
        // Jeu sans fichier de patch à part (Origins) : tout passe par les annexes.
        poser_annexes(j, jeu, travail, &mut etat, &anims)?;
        etat["Remplacees"] = json!(liste);
        fs::write(&chemin_etat, serde_json::to_vec_pretty(&etat).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        println!("posé dans le jeu : {} animation(s)", anims.len());
        return Ok(());
    }
    let sorties = travail.join("sorties"); fs::create_dir_all(&sorties).map_err(|e| e.to_string())?;
    let fait = sorties.join(patch);
    fs::write(&fait, &forge).map_err(|e| e.to_string())?;
    let dans_jeu = jeu.join(patch);
    let sauv = travail.join("sauvegardes"); fs::create_dir_all(&sauv).map_err(|e| e.to_string())?;
    if etat.get("Origine").is_none() {
        // Premier replacer : on garde ce qu'il y avait avant nous, pour « rétablir ».
        etat["Origine"] = if dans_jeu.exists() {
            let d = sauv.join(format!("origine-{}-{patch}", horodatage()));
            copier_verifie(&dans_jeu, &d)?;
            json!(d.file_name().unwrap().to_string_lossy())
        } else { json!(null) };
    } else if dans_jeu.exists() {
        copier_verifie(&dans_jeu, &sauv.join(format!("{}-{patch}", horodatage())))?;
    }
    let h = copier_verifie(&fait, &dans_jeu)?;
    poser_annexes(j, jeu, travail, &mut etat, &anims)?;
    etat["Remplacees"] = json!(liste);
    etat["Empreinte"] = json!(h);
    fs::write(&chemin_etat, serde_json::to_vec_pretty(&etat).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("posé dans le jeu : {patch} ({} animation(s), {} octets, empreinte {h})", anims.len(), forge.len());
    Ok(())
}

fn feuille(f: &str) -> String { Path::new(f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() }

/// Fichiers annexes du jeu (voir `Jeu::annexes`) : sauvegardés au premier passage, puis toujours
/// reconstruits depuis cette sauvegarde avec les animations voulues (sans elles : l'original est remis).
fn poser_annexes(j: &dyn Jeu, jeu: &Path, travail: &Path, etat: &mut Value, anims: &[(u64, Vec<u8>)]) -> Res<()> {
    let sauv = travail.join("sauvegardes");
    if !j.annexes().is_empty() {
        fs::create_dir_all(&sauv).map_err(|e| e.to_string())?;
        fs::create_dir_all(travail.join("sorties")).map_err(|e| e.to_string())?;
    }
    for f in j.annexes() {
        let dans_jeu = jeu.join(f);
        if !dans_jeu.exists() { continue; }
        if etat["Annexes"][*f].as_str().is_none() {
            let d = sauv.join(format!("origine-{}-{}", horodatage(), feuille(f)));
            copier_verifie(&dans_jeu, &d)?;
            if !etat["Annexes"].is_object() { etat["Annexes"] = json!({}); }
            etat["Annexes"][*f] = json!(d.file_name().unwrap().to_string_lossy());
        }
        let origine = sauv.join(etat["Annexes"][*f].as_str().unwrap());
        let b = fs::read(&origine).map_err(|e| format!("{} : {e}", origine.display()))?;
        match j.fabriquer_annexe(&b, anims)? {
            Some(n) => {
                let fait = travail.join("sorties").join(feuille(f));
                fs::write(&fait, &n).map_err(|e| e.to_string())?;
                drop(n);
                let h = copier_verifie(&fait, &dans_jeu)?;
                fs::remove_file(&fait).ok();
                println!("posé dans le jeu : {f} (empreinte {h})");
            }
            None => { copier_verifie(&origine, &dans_jeu)?; println!("{f} : aucune animation concernée, original remis"); }
        }
    }
    Ok(())
}

/// Remet les annexes sauvegardées dans le jeu.
fn remettre_annexes(jeu: &Path, travail: &Path, etat: &Value) -> Res<()> {
    if let Some(m) = etat["Annexes"].as_object() {
        for (f, s) in m {
            let h = copier_verifie(&travail.join("sauvegardes").join(s.as_str().unwrap_or("")), &jeu.join(f))?;
            println!("{f} : original remis (empreinte {h})");
        }
    }
    Ok(())
}

/// Remet le jeu dans l'état d'avant le premier « replacer ».
fn retablir(j: &dyn Jeu, jeu: &Path, travail: &Path) -> Res<()> {
    let patch = j.fichier_patch();
    if jeu_ouvert(j) { return Err("le jeu est ouvert : ferme-le avant de rétablir".into()); }
    let chemin_etat = travail.join("jeu.json");
    let etat = lire_json(&chemin_etat).map_err(|_| "rien à rétablir (aucun replacer fait)".to_string())?;
    if !patch.is_empty() {
        let dans_jeu = jeu.join(patch);
        if dans_jeu.exists() {
            let sauv = travail.join("sauvegardes");
            copier_verifie(&dans_jeu, &sauv.join(format!("{}-{patch}", horodatage())))?;
        }
        match etat["Origine"].as_str() {
            Some(f) => { let h = copier_verifie(&travail.join("sauvegardes").join(f), &dans_jeu)?; println!("fichier d'avant remis ({f}, empreinte {h})"); }
            None => { if dans_jeu.exists() { fs::remove_file(&dans_jeu).map_err(|e| e.to_string())?; } println!("{patch} retiré : le jeu est d'origine"); }
        }
    }
    remettre_annexes(jeu, travail, &etat)?;
    fs::remove_file(&chemin_etat).map_err(|e| e.to_string())?;
    Ok(())
}

/// Retire notre fichier du jeu (sauvegardé) et oublie les animations replacées ; l'origine reste notée pour « rétablir ».
fn vider(j: &dyn Jeu, jeu: &Path, travail: &Path) -> Res<()> {
    let patch = j.fichier_patch();
    if jeu_ouvert(j) { return Err("le jeu est ouvert : ferme-le avant de vider".into()); }
    let chemin_etat = travail.join("jeu.json");
    let mut etat = lire_json(&chemin_etat).map_err(|_| "rien à vider (aucun replacer fait)".to_string())?;
    let dans_jeu = jeu.join(patch);
    if !patch.is_empty() && dans_jeu.exists() {
        let sauv = travail.join("sauvegardes"); fs::create_dir_all(&sauv).map_err(|e| e.to_string())?;
        copier_verifie(&dans_jeu, &sauv.join(format!("{}-{patch}", horodatage())))?;
        fs::remove_file(&dans_jeu).map_err(|e| e.to_string())?;
    }
    remettre_annexes(jeu, travail, &etat)?;
    etat["Remplacees"] = json!([]);
    etat["Empreinte"] = json!(null);
    fs::write(&chemin_etat, serde_json::to_vec_pretty(&etat).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{} vidé : plus aucune animation remplacée", if patch.is_empty() { "jeu" } else { patch });
    Ok(())
}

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
