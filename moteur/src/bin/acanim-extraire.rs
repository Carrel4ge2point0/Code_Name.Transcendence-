//! acanim-extraire — module d'extraction d'AC Animations.
//! Lit les .forge du jeu (jamais en écriture) et dépose les animations en JSON dans un dossier de travail.
//!
//!   acanim-extraire indexer   DOSSIER_JEU DOSSIER_TRAVAIL [--avec-mods]
//!   acanim-extraire chercher  DOSSIER_TRAVAIL MOTIF
//!   acanim-extraire extraire  DOSSIER_JEU DOSSIER_TRAVAIL NOM|0xID...
//!   acanim-extraire squelette DOSSIER_JEU DOSSIER_TRAVAIL [VARIANTE]   (Origins : femme)
//!   acanim-extraire mesurer   DOSSIER_JEU DOSSIER_TRAVAIL   (part des animations décodées, sans rien écrire)
//!   acanim-extraire inventaire ARCHIVE                     (types de ressources d'une archive : pour brancher un jeu)
//!
//! Option `--jeu NOM` (mirage par défaut, ou celui du dossier de travail) : voir `jeux/mod.rs`.
//! Ce fichier ne connaît aucun format de jeu : il passe par le trait `Jeu`.
use acanim::jeux::{self, Jeu};
use acanim::{empreinte, lire_index, nom_fichier, Ligne, Res};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::panic::AssertUnwindSafe;
use std::path::Path;

fn indexer(j: &dyn Jeu, jeu: &Path, travail: &Path, avec_mods: bool) -> Res<()> {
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

fn chercher(travail: &Path, motif: &str) -> Res<()> {
    let m = motif.to_lowercase();
    let mut n = 0;
    for l in lire_index(travail)? {
        if l.nom.to_lowercase().contains(&m) { println!("{:#x}\t{}\t{}", l.id, l.nom, l.forge); n += 1; }
    }
    println!("{n} résultat(s)");
    Ok(())
}

/// Empreinte FNV-1a 64 bits : sert à vérifier que le moule n'a pas changé entre l'extraction et le replacement.
fn extraire(j: &dyn Jeu, jeu: &Path, travail: &Path, demandes: &[String]) -> Res<()> {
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
fn exporter_squelette(j: &dyn Jeu, jeu: &Path, travail: &Path, variante: Option<&str>) -> Res<()> {
    let mut doc = match variante { Some(v) => j.squelette_variante(jeu, v)?, None => j.squelette(jeu)? };
    doc["Jeu"] = j.nom().into();
    fs::create_dir_all(travail).map_err(|e| e.to_string())?;
    fs::write(travail.join("squelette.json"), serde_json::to_vec_pretty(&doc).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("squelette : {} os", doc["Os"].as_array().map_or(0, |v| v.len()));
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
fn inventaire(j: &dyn Jeu, archive: &Path) -> Res<()> {
    std::panic::set_hook(Box::new(|_| {}));
    let mut f = j.ouvrir(archive)?;
    let mut types: BTreeMap<u32, (usize, String)> = BTreeMap::new();
    let mut echecs: BTreeMap<String, usize> = BTreeMap::new();
    for i in 0..f.nombre() {
        match f.ressource(i, false) {
            Ok(d) if d.len() >= 12 => {
                let t = u32::from_le_bytes(d[..4].try_into().unwrap());
                let n = u32::from_le_bytes(d[8..12].try_into().unwrap()) as usize;
                let nom = d.get(12..12 + n.min(80)).map(|s| String::from_utf8_lossy(s).to_string()).unwrap_or_default();
                let e = types.entry(t).or_insert((0, nom)); e.0 += 1;
            }
            Ok(_) => *echecs.entry("trop court".into()).or_default() += 1,
            Err(e) => *echecs.entry(e).or_default() += 1,
        }
    }
    let mut v: Vec<_> = types.into_iter().collect();
    v.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for (t, (n, nom)) in v { println!("{t:08x}\t{n}\t{nom}"); }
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
        Some("squelette") if a.len() == 3 || a.len() == 4 => exporter_squelette(&*j(&p(2))?, &p(1), &p(2), a.get(3).map(String::as_str)),
        _ => Err("Usage (option --jeu mirage|origins|unity|valhalla) :\n  acanim-extraire indexer   DOSSIER_JEU DOSSIER_TRAVAIL [--avec-mods]\n  acanim-extraire chercher  DOSSIER_TRAVAIL MOTIF\n  acanim-extraire extraire  DOSSIER_JEU DOSSIER_TRAVAIL NOM|0xID...\n  acanim-extraire squelette DOSSIER_JEU DOSSIER_TRAVAIL [VARIANTE]\n  acanim-extraire mesurer   DOSSIER_JEU DOSSIER_TRAVAIL".into()),
    }
}

fn main() { acanim::terminer(run()); }
