//! Dossier de travail : indexer et extraire (entrée), replacer, vider et rétablir (sortie).
//! Partagé par `acanim-extraire`, `acanim-replacer` et le programme tout-en-un `ac-animations`.
//! Ne connaît aucun format de jeu : tout passe par le trait `Jeu`.
use crate::jeux::{self, Jeu};
use crate::{empreinte, lire_index, lire_json, nom_fichier, Ligne, Res};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub fn indexer(j: &dyn Jeu, jeu: &Path, travail: &Path, avec_mods: bool) -> Res<()> {
    std::panic::set_hook(Box::new(|_| {}));
    // identifiant -> (rang, forge, nom) : on garde la version que le jeu charge.
    let mut vues: BTreeMap<u64, (u32, String, String)> = BTreeMap::new();
    let (mut echecs, mut doublons) = (0usize, 0usize);
    for chemin in j.archives(jeu, avec_mods)? {
        // Chemin relatif au dossier du jeu (les DLC de Valhalla sont dans des sous-dossiers).
        let fichier = chemin.strip_prefix(jeu).unwrap_or(&chemin).to_string_lossy().to_string();
        let mut f = match j.ouvrir(&chemin) { Ok(f) => f, Err(e) => { eprintln!("{fichier} : {e}"); continue; } };
        let mut n = 0;
        for i in 0..f.nombre() {
            let d = match f.ressource(i, false) { Ok(d) => d, Err(_) => { echecs += 1; continue; } };
            let Some(nom) = j.animation(&d) else { continue };
            n += 1;
            let id = f.identifiant(i);
            let r = j.priorite(&fichier);
            match vues.get(&id) {
                Some((r0, _, _)) if *r0 >= r => doublons += 1,
                Some(_) => { doublons += 1; vues.insert(id, (r, fichier.clone(), nom)); }
                None => { vues.insert(id, (r, fichier.clone(), nom)); }
            }
        }
        println!("{fichier} : {n} animations");
    }
    fs::create_dir_all(travail).map_err(|e| e.to_string())?;
    let mut s = String::from("forge\tidentifiant\tnom\n");
    for (id, (_, f, nom)) in &vues { s += &format!("{f}\t{id:#x}\t{nom}\n"); }
    fs::write(travail.join("index.tsv"), s).map_err(|e| e.to_string())?;
    // Le jeu est noté dans le dossier de travail : les commandes suivantes le retrouvent sans --jeu.
    let chemin_manifeste = travail.join("manifeste.json");
    if !chemin_manifeste.exists() {
        let m = json!({"Format": "AC-Animations-travail/1", "Jeu": j.nom(), "Animations": {}});
        fs::write(&chemin_manifeste, serde_json::to_vec_pretty(&m).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    println!("BILAN animations={} remplacees_par_un_patch={doublons} illisibles={echecs}", vues.len());
    Ok(())
}

/// Empreinte FNV-1a 64 bits : sert à vérifier que le moule n'a pas changé entre l'extraction et le replacement.
pub fn extraire(j: &dyn Jeu, jeu: &Path, travail: &Path, demandes: &[String]) -> Res<()> {
    let index = lire_index(travail)?;
    let mut choisies: Vec<&Ligne> = vec![];
    for d in demandes {
        let l = if let Some(h) = d.strip_prefix("0x") {
            let id = u64::from_str_radix(h, 16).map_err(|_| format!("identifiant invalide : {d}"))?;
            index.iter().find(|l| l.id == id)
        } else {
            index.iter().find(|l| l.nom == *d)
        };
        choisies.push(l.ok_or_else(|| format!("introuvable dans l'index : {d}"))?);
    }
    for sous in ["moules", "animations"] { fs::create_dir_all(travail.join(sous)).map_err(|e| e.to_string())?; }
    let chemin_manifeste = travail.join("manifeste.json");
    let mut manifeste: Value = fs::read(&chemin_manifeste).ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({"Format": "AC-Animations-travail/1", "Jeu": j.nom(), "Animations": {}}));
    let mut ouvertes: BTreeMap<String, Box<dyn jeux::Archive>> = BTreeMap::new();
    let mut erreurs = 0;
    for l in choisies {
        if !ouvertes.contains_key(&l.forge) { ouvertes.insert(l.forge.clone(), j.ouvrir(&jeu.join(&l.forge))?); }
        let f = ouvertes.get_mut(&l.forge).unwrap();
        let rang = f.rang_de(l.id).ok_or("identifiant absent de l'archive (index périmé ?)")?;
        let brut = f.ressource(rang, true)?;
        let base = nom_fichier(&l.nom, l.id);
        fs::write(travail.join("moules").join(format!("{base}.bin")), &brut).map_err(|e| e.to_string())?;
        let (etat, detail) = match j.decoder(brut.clone()) {
            Ok(m) => {
                let doc = m.document();
                let texte = serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?;
                fs::write(travail.join("animations").join(format!("{base}.json")), texte).map_err(|e| e.to_string())?;
                // Contrôle immédiat : le JSON non modifié doit redonner exactement le moule.
                let rt = m.encoder(&doc).map(|b| b == m.original()).unwrap_or(false);
                println!("{} : {} pistes ({} modifiables), {:.2} s, aller-retour {}", l.nom, m.pistes(), m.pistes_decodees(), m.duree(), if rt { "identique" } else { "DIFFÉRENT" });
                if rt { ("extraite", json!(null)) } else { erreurs += 1; ("aller-retour-different", json!(null)) }
            }
            Err(e) => { println!("{} : moule gardé mais non décodé ({e})", l.nom); erreurs += 1; ("non-decodee", json!(e)) }
        };
        manifeste["Animations"][&base] = json!({
            "Nom": l.nom, "Forge": l.forge, "Identifiant": format!("{:#x}", l.id),
            "Moule": format!("moules/{base}.bin"), "Empreinte": empreinte(&brut),
            "Json": if etat == "non-decodee" { json!(null) } else { json!(format!("animations/{base}.json")) },
            "Etat": etat, "Erreur": detail,
        });
    }
    fs::write(&chemin_manifeste, serde_json::to_vec_pretty(&manifeste).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if erreurs > 0 { return Err(format!("{erreurs} animation(s) non décodée(s) ou incohérente(s)")); }
    Ok(())
}

/// Dépose le squelette du personnage en JSON (squelette.json) pour l'add-on Blender.
pub fn exporter_squelette(j: &dyn Jeu, jeu: &Path, travail: &Path, variante: Option<&str>) -> Res<()> {
    let mut doc = match variante { Some(v) => j.squelette_variante(jeu, v)?, None => j.squelette(jeu)? };
    doc["Jeu"] = j.nom().into();
    fs::create_dir_all(travail).map_err(|e| e.to_string())?;
    fs::write(travail.join("squelette.json"), serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("squelette : {} os", doc["Os"].as_array().map_or(0, |v| v.len()));
    Ok(())
}

pub fn horodatage() -> String {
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

pub fn jeu_ouvert(j: &dyn Jeu) -> bool {
    if !cfg!(windows) { return false; }
    let p = j.processus();
    crate::commande("tasklist").args(["/FI", &format!("IMAGENAME eq {p}.exe"), "/NH"]).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains(p)).unwrap_or(false)
}

/// Copie `source` vers `cible` et vérifie l'empreinte de la copie.
pub fn copier_verifie(source: &Path, cible: &Path) -> Res<String> {
    let b = fs::read(source).map_err(|e| format!("{} : {e}", source.display()))?;
    fs::copy(source, cible).map_err(|e| format!("{} : {e}", cible.display()))?;
    let (a, c) = (empreinte(&b), empreinte(&fs::read(cible).map_err(|e| e.to_string())?));
    if a != c { return Err(format!("copie différente de la source ({})", cible.display())); }
    Ok(a)
}

/// Réencode les animations demandées (JSON modifié dans le moule d'origine) et les pose dans le jeu.
/// Les animations déjà replacées restent dans le fichier : il contient toujours l'ensemble.
pub fn replacer(j: &dyn Jeu, jeu: &Path, travail: &Path, noms: &[String]) -> Res<()> {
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
pub fn retablir(j: &dyn Jeu, jeu: &Path, travail: &Path) -> Res<()> {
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
pub fn vider(j: &dyn Jeu, jeu: &Path, travail: &Path) -> Res<()> {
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
