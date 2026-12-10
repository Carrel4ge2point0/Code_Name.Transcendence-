//! LZO2A : décompression (format public de lzo de M. Oberhumer, lzo2a_d.c). Compression de type 2 des
//! blocs des .forge d'AC2, Brotherhood et Revelations. Un flux de bits (poids faible d'abord, octets lus
//! à la demande) choisit entre un littéral, une petite copie (distance sur un octet) et une grande copie.

pub fn decompresser(src: &[u8], taille: usize) -> Result<Vec<u8>, String> {
    let mut d: Vec<u8> = Vec::with_capacity(taille);
    let (mut ip, mut b, mut k) = (0usize, 0u32, 0u32);
    let octet = |ip: &mut usize| -> Result<u8, String> {
        let x = *src.get(*ip).ok_or("lzo2a : fin inattendue")?;
        *ip += 1;
        Ok(x)
    };
    macro_rules! bits {
        ($j:expr) => {{
            while k < $j { b |= (octet(&mut ip)? as u32) << k; k += 8; }
            let v = b & ((1u32 << $j) - 1);
            b >>= $j; k -= $j;
            v
        }};
    }
    let copier = |d: &mut Vec<u8>, dist: usize, n: usize| -> Result<(), String> {
        let s = d.len().checked_sub(dist).ok_or("lzo2a : distance hors limites")?;
        for i in 0..n { let x = d[s + i]; d.push(x); }
        Ok(())
    };
    loop {
        if bits!(1) == 0 { let x = octet(&mut ip)?; d.push(x); continue; }
        if bits!(1) == 0 {
            let n = 2 + bits!(2) as usize;
            let dist = 1 + octet(&mut ip)? as usize;
            copier(&mut d, dist, n)?;
            continue;
        }
        let t = octet(&mut ip)? as usize;
        let dist = (t & 31) | ((octet(&mut ip)? as usize) << 5);
        let mut n = t >> 5;
        if n == 0 {
            n = 9;
            loop { let x = octet(&mut ip)?; if x != 0 { n += x as usize; break; } n += 255; }
        } else {
            if dist == 0 { break; }
            n += 2;
        }
        copier(&mut d, dist, n)?;
    }
    if d.len() != taille { return Err(format!("lzo2a : {} octets au lieu de {taille}", d.len())); }
    Ok(d)
}
