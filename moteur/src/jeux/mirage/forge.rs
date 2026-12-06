//! Lecture des archives .forge (Anvil, Mirage). Lecture seule : aucun fichier n'est ouvert en écriture.
//! Repris du lecteur de Puppet Killer.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAGIE_BLOC: [u8; 8] = [0x33, 0xAA, 0xFB, 0x57, 0x99, 0xFA, 0x04, 0x10];
pub const TYPE_ANIMATION: u32 = 0x0fa3067f;

fn u32_a(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64_a(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }

fn lire_a(f: &mut File, pos: u64, buf: &mut [u8]) -> Result<(), String> {
    f.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
    f.read_exact(buf).map_err(|e| e.to_string())
}

pub struct Entree { pub position: u64, pub identifiant: u64, pub taille: u32 }

pub struct Forge { f: File, pub entrees: Vec<Entree> }

impl Forge {
    pub fn ouvrir(chemin: &Path) -> Result<Forge, String> {
        let mut f = File::open(chemin).map_err(|e| format!("{}: {e}", chemin.display()))?;
        let taille_fichier = f.metadata().map_err(|e| e.to_string())?.len();
        let mut tete = [0u8; 21];
        lire_a(&mut f, 0, &mut tete)?;
        if &tete[..9] != b"scimitar\0" { return Err("pas un fichier forge".into()); }
        let debut = u64_a(&tete, 13);
        let mut t = [0u8; 0x3C];
        lire_a(&mut f, debut, &mut t)?;
        let nombre = u32_a(&t, 0) as usize;
        let pos = u64_a(&t, 0x34);
        if pos >= taille_fichier || nombre as u64 * 20 > taille_fichier {
            return Err(format!("table incohérente : {pos:#x}, {nombre} entrées"));
        }
        let mut brut = vec![0u8; nombre * 20];
        lire_a(&mut f, pos, &mut brut)?;
        let entrees = brut.chunks_exact(20)
            .map(|c| Entree { position: u64_a(c, 0), identifiant: u64_a(c, 8), taille: u32_a(c, 16) })
            .filter(|e| e.position + e.taille as u64 <= taille_fichier)
            .collect();
        Ok(Forge { f, entrees })
    }

    /// Décompresse un bloc (au plus `limite` morceaux). Rend ses données et la position qui suit.
    fn bloc(&mut self, pos: u64, fin: u64, limite: usize) -> Result<(Vec<u8>, u64), String> {
        let mut t = [0u8; 19];
        lire_a(&mut self.f, pos, &mut t)?;
        if t[..8] != MAGIE_BLOC { return Err("pas de bloc ici".into()); }
        let n = u32_a(&t, 15) as u64;
        if n == 0 || n > 1 << 20 || pos + 19 + 8 * n > fin { return Err("table de bloc incohérente".into()); }
        let mut table = vec![0u8; 8 * n as usize];
        lire_a(&mut self.f, pos + 19, &mut table)?;
        let mut cur = pos + 19 + 8 * n;
        let mut sortie = Vec::new();
        for (rang, c) in table.chunks_exact(8).enumerate() {
            let (brut, comp) = (u32_a(c, 0) as usize, u32_a(c, 4) as usize);
            if cur + 4 + comp as u64 > fin { return Err("morceau hors de l'entrée".into()); }
            if rang >= limite { cur += 4 + comp as u64; continue; }
            let mut d = vec![0u8; comp];
            lire_a(&mut self.f, cur + 4, &mut d)?;
            if brut == comp {
                sortie.extend_from_slice(&d);
            } else {
                let debut = sortie.len();
                sortie.resize(debut + brut, 0);
                let tampon = &mut sortie[debut..];
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    oozextract::Extractor::new().read_from_slice(&d, tampon)
                }));
                match r {
                    Ok(Ok(n)) if n == brut => {}
                    Ok(Ok(n)) => return Err(format!("longueur {n} au lieu de {brut}")),
                    Ok(Err(e)) => return Err(format!("décompression : {e:?}")),
                    Err(_) => return Err("décompression : plantage".into()),
                }
            }
            cur += 4 + comp as u64;
        }
        Ok((sortie, cur))
    }

    /// Index d'un paquet d'animations (entrée à deux blocs, le premier = u16 nombre puis (u64 id, u32 taille, u16)) :
    /// rend la liste des identifiants, ou None si l'entrée n'a pas cette forme. Ne décompresse que le 1er bloc.
    pub fn index_paquet(&mut self, rang: usize) -> Option<Vec<u64>> {
        let (debut, taille) = (self.entrees[rang].position, self.entrees[rang].taille);
        let fin = debut + taille as u64;
        let (_, suite) = self.bloc(debut, fin, 0).ok()?;
        let mut m = [0u8; 8];
        if suite + 19 > fin || lire_a(&mut self.f, suite, &mut m).is_err() || m != MAGIE_BLOC { return None; }
        let (d, _) = self.bloc(debut, fin, usize::MAX).ok()?;
        if d.len() < 2 { return None; }
        let nb = u16::from_le_bytes([d[0], d[1]]) as usize;
        if nb < 2 || d.len() != 2 + 14 * nb { return None; }
        Some((0..nb).map(|j| u64_a(&d, 2 + 14 * j)).collect())
    }

    /// Données décompressées du dernier bloc de l'entrée (la ressource elle-même).
    /// `limite` borne le nombre de morceaux lus (1 suffit pour le type et le nom).
    pub fn ressource(&mut self, rang: usize, limite: usize) -> Result<Vec<u8>, String> {
        let (debut, taille) = (self.entrees[rang].position, self.entrees[rang].taille);
        let fin = debut + taille as u64;
        let (mut pos, mut dernier) = (debut, None);
        while pos + 19 <= fin {
            let mut m = [0u8; 8];
            if lire_a(&mut self.f, pos, &mut m).is_err() || m != MAGIE_BLOC { break; }
            let (d, suite) = self.bloc(pos, fin, limite)?;
            pos = suite;
            dernier = Some(d);
        }
        dernier.ok_or_else(|| "aucun bloc".into())
    }
}

/// Type et nom d'une ressource : type u32, taille u32, longueur u32, puis le nom.
pub fn type_et_nom(d: &[u8]) -> Option<(u32, String)> {
    if d.len() < 12 { return None; }
    let brut = u32_a(d, 8);
    if brut & 0x4000_0000 != 0 {
        // Nom chiffré (Valhalla) : on garde ses 8 premiers octets comme étiquette.
        let n = ((brut & 0x3fff_ffff) as usize).div_ceil(16) * 16;
        let nom = d.get(12..12 + n.min(8)).map(|x| format!("chiffre_{}", x.iter().map(|c| format!("{c:02x}")).collect::<String>())).unwrap_or_default();
        return Some((u32_a(d, 0), nom));
    }
    let n = brut as usize;
    let nom = if n > 0 && n < 512 && 12 + n <= d.len() && d[12..12 + n].iter().all(|c| (32..127).contains(c)) {
        String::from_utf8_lossy(&d[12..12 + n]).to_string()
    } else { String::new() };
    Some((u32_a(d, 0), nom))
}
