//! ac-animations — le lanceur d'AC Animations, le seul fichier que le joueur ouvre.
//!
//! Double-clic : une fenêtre (Windows, page web affichée par WebView2) qui
//!   - montre les jeux trouvés sur le PC ;
//!   - trouve Blender (4.2 ou plus), y installe l'add-on (dossier `blender/ac_animations` à côté du programme),
//!     l'active et le règle « sur cette machine » avec les modules posés à côté du programme ;
//!   - ouvre Blender. Tout le travail sur les animations se fait ensuite dans Blender.
//! La fenêtre n'a pas besoin des droits d'administrateur : c'est l'add-on qui les demande à Windows au moment
//! d'écrire dans un jeu.
//!
//! En ligne de commande (mode tout-en-un d'origine : le reverse vault sur les éjections, droits d'administrateur requis) :
//!   ac-animations jeux
//!   ac-animations installer JEU DOSSIER_JEU ANIMATION.json
//!   ac-animations retirer   JEU DOSSIER_JEU
#![cfg_attr(windows, windows_subsystem = "windows")]
use acanim::{auto, Res};
use std::path::Path;

fn ligne_de_commande(a: &[String]) -> Res<()> {
    match a.first().map(String::as_str) {
        Some("jeux") => {
            for (r, d) in auto::jeux_installes() { println!("{}\t{}\t{}", r.jeu, r.titre, d.display()); }
            Ok(())
        }
        Some("installer") if a.len() == 4 => auto::installer(&a[1], Path::new(&a[2]), Path::new(&a[3])),
        Some("retirer") if a.len() == 3 => auto::retirer(&a[1], Path::new(&a[2])),
        Some("blender") => {
            match blender::trouver() { Some(b) => println!("{}\t{}", b.version, b.exe.display()), None => println!("Blender introuvable") }
            Ok(())
        }
        Some("installer-addon") => {
            let b = blender::trouver().ok_or("Blender introuvable")?;
            blender::installer(&b, &|l| println!("{l}"))
        }
        _ => Err("Usage : ac-animations jeux | blender | installer-addon | installer JEU DOSSIER_JEU ANIMATION.json | retirer JEU DOSSIER_JEU".into()),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if !a.is_empty() {
        if let Err(e) = ligne_de_commande(&a) { println!("ERREUR : {e}"); std::process::exit(1); }
        return;
    }
    #[cfg(windows)]
    fenetre::lancer();
    #[cfg(not(windows))]
    eprintln!("La fenêtre n'existe que sous Windows ; en ligne de commande : ac-animations jeux");
}

/// Blender : trouver l'installation, y poser et régler l'add-on.
mod blender {
    use acanim::Res;
    use std::fs;
    use std::path::{Path, PathBuf};

    pub struct Blender { pub exe: PathBuf, pub version: String }

    /// « 4.2 » à partir de « Blender 4.2.3 LTS » (sortie de --version) ; None si moins de 4.2.
    fn version_de(exe: &Path) -> Option<String> {
        let mut c = std::process::Command::new(exe);
        c.arg("--version");
        #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
        let o = c.output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout);
        let v = t.lines().find_map(|l| l.trim().strip_prefix("Blender "))?.split_whitespace().next()?.to_string();
        let mut n = v.split('.').map(|x| x.parse::<u32>().unwrap_or(0));
        let (a, b) = (n.next()?, n.next()?);
        ((a, b) >= (4, 2)).then(|| format!("{a}.{b}"))
    }

    fn candidats() -> Vec<PathBuf> {
        let mut v = vec![];
        for racine in [r"C:\Program Files\Blender Foundation", r"C:\Program Files (x86)\Steam\steamapps\common"] {
            for e in fs::read_dir(racine).into_iter().flatten().flatten() {
                let p = e.path().join("blender.exe");
                if p.is_file() { v.push(p); }
            }
        }
        // Programme associé aux fichiers .blend (installations ailleurs, Microsoft Store compris).
        #[cfg(windows)]
        if let Ok(o) = acanim::commande("reg").args(["query", r"HKCR\blendfile\shell\open\command", "/ve"]).output() {
            for l in String::from_utf8_lossy(&o.stdout).lines() {
                if let Some(c) = l.split("REG_SZ").nth(1) {
                    let c = c.trim();
                    let exe = if let Some(r) = c.strip_prefix('"') { r.split('"').next().unwrap_or("") } else { c.split(' ').next().unwrap_or("") };
                    let p = PathBuf::from(exe.replace("blender-launcher.exe", "blender.exe"));
                    if p.is_file() { v.push(p); }
                }
            }
        }
        v.dedup();
        v
    }

    /// La version la plus récente de Blender (4.2 ou plus) trouvée sur le PC.
    pub fn trouver() -> Option<Blender> {
        let mut t: Vec<Blender> = candidats().into_iter().filter_map(|exe| version_de(&exe).map(|version| Blender { exe, version })).collect();
        t.sort_by_key(|b| b.version.split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>());
        t.pop()
    }

    /// Dossier des réglages de Blender pour cette version (%APPDATA%\Blender Foundation\Blender\X.Y).
    fn reglages(b: &Blender) -> PathBuf {
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
        appdata.join("Blender Foundation").join("Blender").join(&b.version)
    }

    fn dossier_programme() -> PathBuf {
        std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)).unwrap_or_default()
    }

    fn copier(de: &Path, vers: &Path) -> Res<()> {
        fs::create_dir_all(vers).map_err(|e| format!("{}: {e}", vers.display()))?;
        for e in fs::read_dir(de).map_err(|e| format!("{}: {e}", de.display()))?.flatten() {
            let (s, d) = (e.path(), vers.join(e.file_name()));
            if e.file_name() == "__pycache__" { continue; }
            if s.is_dir() { copier(&s, &d)?; } else { fs::copy(&s, &d).map_err(|e| format!("{}: {e}", d.display()))?; }
        }
        Ok(())
    }

    /// État de l'add-on dans ce Blender : "a-jour", "ancien" (fichiers différents de ceux du programme) ou "absent".
    pub fn etat_addon(b: &Blender) -> &'static str {
        let ici = dossier_programme().join("blender").join("ac_animations").join("__init__.py");
        let la = reglages(b).join("scripts").join("addons").join("ac_animations").join("__init__.py");
        match (fs::read(&ici), fs::read(&la)) {
            (_, Err(_)) => "absent",
            (Ok(a), Ok(c)) if a == c && reglages(b).join("config").join("userpref.blend").exists() => "a-jour",
            _ => "ancien",
        }
    }

    /// Copie l'add-on dans les réglages de Blender, puis lance Blender sans fenêtre pour l'activer et le régler
    /// (moteur sur cette machine, modules à côté du programme) et enregistrer les préférences.
    pub fn installer(b: &Blender, dire: &dyn Fn(String)) -> Res<()> {
        let source = dossier_programme().join("blender").join("ac_animations");
        if !source.join("__init__.py").is_file() { return Err(format!("add-on absent : {} (décompresse tout le zip)", source.display())); }
        let cible = reglages(b).join("scripts").join("addons").join("ac_animations");
        dire(format!("Copie de l'add-on dans Blender {}…", b.version));
        let _ = fs::remove_dir_all(&cible);
        copier(&source, &cible)?;
        dire("Activation et réglage de l'add-on…".into());
        let modules = dossier_programme().display().to_string();
        let script = format!(concat!(
            "import bpy, addon_utils\n",
            "addon_utils.enable('ac_animations', default_set=True, persistent=True)\n",
            "p = bpy.context.preferences.addons['ac_animations'].preferences\n",
            "p.mode = 'LOCAL'\n",
            "p.acanim = {:?}\n",
            "bpy.context.preferences.use_preferences_save = True\n",
            "bpy.ops.wm.save_userpref()\n",
            "print('ACANIM-OK')\n"), modules);
        let mut c = std::process::Command::new(&b.exe);
        c.args(["--background", "--python-expr", &script]);
        #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
        let o = c.output().map_err(|e| format!("Blender : {e}"))?;
        let sortie = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
        if !sortie.contains("ACANIM-OK") {
            return Err(format!("Blender n'a pas pu activer l'add-on : {}", sortie.lines().rev().take(4).collect::<Vec<_>>().join(" | ")));
        }
        dire(format!("Add-on installé dans Blender {}.", b.version));
        Ok(())
    }

    pub fn ouvrir(b: &Blender) -> Res<()> {
        std::process::Command::new(&b.exe).spawn().map(|_| ()).map_err(|e| format!("Blender : {e}"))
    }
}

#[cfg(windows)]
mod fenetre {
    //! Fenêtre WebView2 (moteur d'Edge, présent sur Windows 10 et 11) : la page `ui/index.html`, embarquée
    //! dans le programme, dessine l'interface ; ses boutons envoient un message au programme, qui répond
    //! par acLigne(texte) (progression) et acEtat(état) (jeux, Blender, add-on).
    use super::blender;
    use acanim::auto;
    use std::ffi::c_void;
    use std::ptr::null_mut;
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
    use tao::window::WindowBuilder;
    use wry::{WebContext, WebViewBuilder};

    const PAGE: &str = include_str!("../../ui/index.html");

    type H = *mut c_void;
    #[link(name = "user32")]
    extern "system" { fn MessageBoxW(h: H, text: *const u16, title: *const u16, t: u32) -> i32; }
    fn w(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
    fn boite(texte: &str, icone: u32) { unsafe { MessageBoxW(null_mut(), w(texte).as_ptr(), w("Transcendence Launcher").as_ptr(), icone); } }

    enum Evenement { Ligne(String), Etat(serde_json::Value), Fermer }

    const TITRES: &[(&str, &str)] = &[("mirage", "Assassin's Creed Mirage"), ("valhalla", "Assassin's Creed Valhalla"),
        ("origins", "Assassin's Creed Origins"), ("unity", "Assassin's Creed Unity"), ("ac3", "Assassin's Creed III Remastered"),
        ("revelations", "Assassin's Creed Revelations"), ("brotherhood", "Assassin's Creed Brotherhood"), ("ac1", "Assassin's Creed")];

    /// Ce que la page affiche : jeux trouvés, Blender et l'état de l'add-on.
    fn etat() -> serde_json::Value {
        let trouves = auto::tous_les_jeux();
        let jeux: Vec<serde_json::Value> = TITRES.iter().filter_map(|(id, titre)| trouves.iter().find(|(n, _)| n == id)
            .map(|(_, d)| serde_json::json!({ "id": id, "titre": titre, "chemin": d.display().to_string() }))).collect();
        let b = blender::trouver();
        serde_json::json!({ "jeux": jeux,
            "blender": b.as_ref().map(|b| serde_json::json!({ "version": b.version, "chemin": b.exe.display().to_string(), "addon": blender::etat_addon(b) })) })
    }

    /// Installe l'add-on si besoin (dans un fil), en racontant à la page, puis renvoie l'état.
    fn preparer(forcer: bool, proxy: EventLoopProxy<Evenement>) {
        std::thread::spawn(move || {
            let dire = |l: String| { let _ = proxy.send_event(Evenement::Ligne(l)); };
            if let Some(b) = blender::trouver() {
                if forcer || blender::etat_addon(&b) != "a-jour" {
                    if let Err(e) = blender::installer(&b, &dire) { dire(format!("ERREUR : {e}")); }
                }
            }
            let _ = proxy.send_event(Evenement::Etat(etat()));
        });
    }

    pub fn lancer() {
        let boucle = EventLoopBuilder::<Evenement>::with_user_event().build();
        let proxy = boucle.create_proxy();
        let fenetre = match WindowBuilder::new().with_title("Transcendence Launcher").with_inner_size(LogicalSize::new(720.0, 520.0))
            .with_min_inner_size(LogicalSize::new(520.0, 400.0)).build(&boucle) {
            Ok(f) => f,
            Err(e) => { boite(&format!("Impossible d'ouvrir la fenêtre : {e}"), 0x10); return; }
        };
        // Données de WebView2 dans le dossier de travail, pas à côté du programme.
        let mut contexte = WebContext::new(Some(auto::dossier_travail("webview")));
        let p = proxy.clone();
        let vue = WebViewBuilder::new_with_web_context(&mut contexte)
            .with_html(PAGE)
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                let Ok(m) = serde_json::from_str::<serde_json::Value>(req.body()) else { return };
                match m["cmd"].as_str().unwrap_or_default() {
                    "pret" => preparer(false, p.clone()),
                    "reinstaller" => preparer(true, p.clone()),
                    "ouvrir" => {
                        let r = blender::trouver().ok_or_else(|| "Blender introuvable".to_string()).and_then(|b| blender::ouvrir(&b));
                        let _ = p.send_event(Evenement::Ligne(match r { Ok(()) => "Blender s'ouvre…".into(), Err(e) => format!("ERREUR : {e}") }));
                    }
                    "lien" => { let _ = acanim::commande("cmd").args(["/c", "start", "", "https://www.blender.org/download/"]).spawn(); }
                    "fermer" => { let _ = p.send_event(Evenement::Fermer); }
                    _ => {}
                }
            })
            .build(&fenetre);
        let vue = match vue {
            Ok(v) => v,
            Err(e) => { boite(&format!("Impossible d'afficher la fenêtre (WebView2 manquant ?) : {e}"), 0x10); return; }
        };

        boucle.run(move |evenement, _, flux| {
            *flux = ControlFlow::Wait;
            let _garde = &contexte;
            match evenement {
                Event::UserEvent(Evenement::Ligne(l)) => { let _ = vue.evaluate_script(&format!("acLigne({})", serde_json::Value::String(l))); }
                Event::UserEvent(Evenement::Etat(e)) => { let _ = vue.evaluate_script(&format!("acEtat({e})")); }
                Event::UserEvent(Evenement::Fermer) | Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flux = ControlFlow::Exit,
                _ => {}
            }
        });
    }
}
