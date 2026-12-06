//! LZO1X : décompression (format public de lzo de M. Oberhumer), et une « compression » qui
//! n'écrit que des littéraux (valide pour tout décompresseur LZO1X ; sert à la sortie, la taille importe peu).

fn compte(src: &[u8], ip: &mut usize, base: usize) -> Result<usize, String> {
    let mut t = 0;
    loop {
        let x = *src.get(*ip).ok_or("lzo : fin inattendue")?;
        *ip += 1;
        if x != 0 { return Ok(t + base + x as usize); }
        t += 255;
    }
}

pub fn decompresser(src: &[u8], taille: usize) -> Result<Vec<u8>, String> {
    let mut d: Vec<u8> = Vec::with_capacity(taille);
    let mut ip = 0usize;
    let lit = |d: &mut Vec<u8>, ip: &mut usize, n: usize| -> Result<(), String> {
        d.extend_from_slice(src.get(*ip..*ip + n).ok_or("lzo : littéraux hors limites")?);
        *ip += n;
        Ok(())
    };
    let mut etat = 0usize;
    if *src.first().ok_or("lzo : vide")? > 17 {
        let n = src[0] as usize - 17;
        ip = 1;
        lit(&mut d, &mut ip, n)?;
        etat = if n >= 4 { 4 } else { n };
    }
    loop {
        let t = *src.get(ip).ok_or("lzo : fin inattendue")? as usize;
        ip += 1;
        let (long, dist, s);
        let octet = |ip: usize| src.get(ip).copied().map(usize::from).ok_or_else(|| "lzo : fin inattendue".to_string());
        let mot = |ip: usize| -> Result<usize, String> { Ok(octet(ip)? | octet(ip + 1)? << 8) };
        if t >= 64 {
            long = (t >> 5) + 1; dist = ((t >> 2) & 7) + (octet(ip)? << 3) + 1; ip += 1; s = t & 3;
        } else if t >= 32 {
            let mut l = t & 31;
            if l == 0 { l = compte(src, &mut ip, 31)?; }
            let v = mot(ip)?; ip += 2;
            long = l + 2; dist = (v >> 2) + 1; s = v & 3;
        } else if t >= 16 {
            let mut l = t & 7;
            if l == 0 { l = compte(src, &mut ip, 7)?; }
            let v = mot(ip)?; ip += 2;
            let dd = ((t & 8) << 11) + (v >> 2);
            if dd == 0 { break; }
            long = l + 2; dist = dd + 0x4000; s = v & 3;
        } else if etat == 0 {
            let mut l = t;
            if l == 0 { l = compte(src, &mut ip, 15)?; }
            lit(&mut d, &mut ip, l + 3)?;
            etat = 4;
            continue;
        } else if etat < 4 {
            long = 2; dist = (t >> 2) + (octet(ip)? << 2) + 1; ip += 1; s = t & 3;
        } else {
            long = 3; dist = (t >> 2) + (octet(ip)? << 2) + 2049; ip += 1; s = t & 3;
        }
        if dist > d.len() { return Err("lzo : distance hors limites".into()); }
        for _ in 0..long { let x = d[d.len() - dist]; d.push(x); }
        lit(&mut d, &mut ip, s)?;
        etat = s;
        if d.len() > taille { return Err("lzo : sortie trop longue".into()); }
    }
    if d.len() != taille { return Err(format!("lzo : {} octets au lieu de {taille}", d.len())); }
    Ok(d)
}

/// Encode `d` en LZO1X avec seulement des littéraux, puis le marqueur de fin.
pub fn stocker(d: &[u8]) -> Vec<u8> {
    let mut s = vec![];
    if d.is_empty() { return vec![0x11, 0, 0]; }
    let n = d.len();
    if n <= 238 { s.push((n + 17) as u8); }
    else {
        // jeton 0 : longueur = 15 + 3 + suite (octets 0 valant 255 chacun)
        s.push(0);
        let mut r = n - 18;
        while r > 255 { s.push(0); r -= 255; }
        s.push(r as u8);
    }
    s.extend_from_slice(d);
    s.extend_from_slice(&[0x11, 0, 0]);
    s
}

fn longueur_suite(s: &mut Vec<u8>, mut r: usize) {
    while r > 255 { s.push(0); r -= 255; }
    s.push(r as u8);
}

/// Littéraux `l` : en tête du flux, ou après une correspondance (dont les 2 bits bas valent alors 0).
fn litteraux(s: &mut Vec<u8>, l: &[u8], debut: bool) {
    let n = l.len();
    if debut && n <= 238 { s.push((n + 17) as u8); }
    else if n - 3 <= 15 { s.push((n - 3) as u8); }
    else { s.push(0); longueur_suite(s, n - 18); }
    s.extend_from_slice(l);
}

/// Compression LZO1X gloutonne (correspondances M3 seulement : distance ≤ 0x4000, longueur ≥ 3).
pub fn compresser(d: &[u8]) -> Vec<u8> {
    if d.len() < 4 { return stocker(d); }
    const MAXD: usize = 0x4000;
    let mut table = vec![usize::MAX; 1 << 14];
    let h = |i: usize| ((u32::from_le_bytes([d[i], d[i + 1], d[i + 2], 0]).wrapping_mul(2654435761)) >> 18) as usize;
    let mut s = vec![];
    let (mut i, mut ancre, mut debut) = (0usize, 0usize, true);
    // Position du mot de distance de la dernière correspondance (pour y glisser 1 à 3 littéraux).
    let mut dernier: Option<usize> = None;
    let emettre_lit = |s: &mut Vec<u8>, l: &[u8], dernier: &mut Option<usize>, debut: &mut bool| {
        if l.is_empty() { return; }
        match *dernier {
            Some(p) if l.len() <= 3 => { s[p] |= l.len() as u8; s.extend_from_slice(l); }
            _ => litteraux(s, l, *debut),
        }
        *debut = false;
    };
    while i + 3 <= d.len() {
        let k = h(i);
        let c = table[k];
        table[k] = i;
        if c != usize::MAX && i - c <= MAXD && d[c..c + 3] == d[i..i + 3] && !(debut && i == 0) {
            let mut n = 3;
            while i + n < d.len() && d[c + n] == d[i + n] { n += 1; }
            emettre_lit(&mut s, &d[ancre..i], &mut dernier, &mut debut);
            debut = false;
            let l = n - 2;
            if l <= 31 { s.push(32 | l as u8); } else { s.push(32); longueur_suite(&mut s, l - 31); }
            let v = (i - c - 1) << 2;
            dernier = Some(s.len());
            s.extend_from_slice(&(v as u16).to_le_bytes());
            for j in i + 1..(i + n).min(d.len().saturating_sub(2)) { table[h(j)] = j; }
            i += n;
            ancre = i;
        } else { i += 1; }
    }
    emettre_lit(&mut s, &d[ancre..], &mut dernier, &mut debut);
    s.extend_from_slice(&[0x11, 0, 0]);
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aller_retour_compression() {
        let mut graine = 1u32;
        for n in [1usize, 2, 3, 4, 5, 17, 100, 300, 5000, 0x8000] {
            for motif in 0..4 {
                let d: Vec<u8> = (0..n).map(|i| match motif {
                    0 => 0,
                    1 => (i % 7) as u8,
                    2 => { graine = graine.wrapping_mul(1103515245).wrapping_add(12345); (graine >> 24) as u8 }
                    _ => if (i / 50) % 2 == 0 { (i % 13) as u8 } else { { graine = graine.wrapping_mul(1103515245).wrapping_add(12345); (graine >> 24) as u8 } }
                }).collect();
                assert_eq!(decompresser(&compresser(&d), n).unwrap(), d, "n={n} motif={motif}");
            }
        }
    }
    #[test]
    fn aller_retour_litteraux() {
        for n in [1usize, 3, 4, 200, 238, 239, 240, 255, 256, 273, 274, 529, 1000, 0x8000] {
            let d: Vec<u8> = (0..n).map(|i| (i * 31 % 251) as u8).collect();
            assert_eq!(decompresser(&stocker(&d), n).unwrap(), d, "n={n}");
        }
    }
}
