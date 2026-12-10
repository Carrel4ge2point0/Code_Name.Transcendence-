//! Décodage et réencodage des animations de Mirage (type 0fa3067f).
//! Le JSON garde l'ordre et l'identifiant de chaque piste ; les pistes non décodées restent en PreserveHex.
use serde_json::{json, Value};
type Res<T> = Result<T, String>;
fn u32at(b: &[u8], p: usize) -> Res<u32> {
    Ok(u32::from_le_bytes(b.get(p..p+4).ok_or("u32 tronqué")?.try_into().unwrap()))
}
fn put(b: &mut [u8], p: usize, n: usize) -> Res<()> {
    let n = u32::try_from(n).map_err(|_| "taille hors u32")?;
    b.get_mut(p..p+4).ok_or("champ absent")?.copy_from_slice(&n.to_le_bytes()); Ok(())
}
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
/// Familles de codecs : (premier code, octets par clé) ; code − base = format des temps (u8, u16, masque).
/// 33, 48 et 57 viennent d'Unity, 39 et 66 d'Origins, 30 et 45 de Revelations (gardés tels quels, non décodés).
/// AC1 : codec = famille × 4 + mode des temps (0 u8, 1 u16 ; pas de masque vu). Familles 1 à 5 : rotations
/// de Mirage sur 2, 3, 4, 6, 8 octets (bases 3 à 15) ; 6 : rotation en flottants (base 24) ; 8, 9, 11, 13, 14 :
/// non décodées (9 = position en millimètres, 3 × i16), lues avec des familles opaques de même taille de clé.
fn family_ac1(t: u8) -> Option<(u8, usize, usize)> {
    let (f, m) = (t >> 2, (t & 3) as usize);
    if m > 1 { return None; }
    let (base, k) = match f { 1=>(3,2), 2=>(6,3), 3=>(9,4), 4=>(12,6), 5=>(15,8), 6=>(24,12), 8=>(30,4), 9=>(33,6), 11=>(39,1), 13=>(45,1), 14=>(48,1), _=>return None };
    Some((base, k, m))
}
fn family_v(t: u8, v: Variante) -> Option<(u8, usize, usize)> { if v==Variante::Ac1 { family_ac1(t) } else { family(t) } }
/// Famille d'un codec (numérotation de Mirage, aussi AC III et la génération AC2) : (codec de base, octets par clé, mode des temps).
pub fn family(t: u8) -> Option<(u8, usize, usize)> {
    for (base,k) in [(78,8),(3,2),(6,3),(9,4),(12,6),(15,8),(18,1),(21,2),(24,12),(27,12),(51,1),(60,1),(33,6),(48,1),(57,4),(39,1),(66,8),(30,4),(45,1)] {
        if t>=base && t<=base+2 {return Some((base,k,(t-base) as usize));}
    } None
}
#[derive(Clone,Debug)]
struct Track { start:usize, end:usize, tag:u8, size:usize, frames:Vec<u32>, data:usize, k:usize, base:u8, editable:bool, extra:usize }
/// Revelations (génération AC2) : entre les pistes, des éléments `fe` + u32 (une valeur constante, sens à établir),
/// gardés tels quels.
fn track_v(b:&[u8], p:usize, variante:Variante) -> Res<Track> {
    if matches!(variante,Variante::Revelations|Variante::Ac1|Variante::Ac3) && b.get(p)==Some(&0xfe) {
        if p+5>b.len() {return Err("élément fe tronqué".into());}
        return Ok(Track{start:p,end:p+5,tag:0xfe,size:0,frames:vec![0],data:p+1,k:4,base:0xfe,editable:false,extra:0});
    }
    track_f(b,p,variante)
}
fn track(b:&[u8], p:usize) -> Res<Track> { track_f(b,p,Variante::Mirage) }
fn track_f(b:&[u8], p:usize, variante:Variante) -> Res<Track> {
    let t=*b.get(p).ok_or("piste absente")?;
    let s=u32at(b,p+1)? as usize;let n=u32at(b,p+5)? as usize;
    if !(1..=100000).contains(&n) {return Err("nombre de clés invalide".into());}
    let f=family_v(t,variante);
    if n==1 && (f.is_none() || matches!(f, Some((51|60,_,_)))) {
        if !(3..64).contains(&s) || t>=0x60 {return Err("piste opaque non reconnue".into());}
        let end=p+9+s-if s%4==0 {4}else{2};
        if end>b.len(){return Err("piste opaque tronquée".into());}
        return Ok(Track{start:p,end,tag:t,size:s,frames:vec![0],data:p+9,k:end-p-9,base:t,editable:false,extra:0});
    }
    let (base,k,j)=f.ok_or("codec inconnu")?;
    let mut frames=vec![0];let mut d=p+9;
    if n>1 { match j {
        0=>{ for _ in 1..n {frames.push(*b.get(d).ok_or("temps tronqué")? as u32);d+=1;} },
        1=>{for _ in 1..n {let a=b.get(d..d+2).ok_or("temps tronqué")?;frames.push(u16::from_le_bytes(a.try_into().unwrap()) as u32);d+=2;}},
        _=>{let len=(*b.get(d).ok_or("masque absent")? & 63) as usize;d+=1; if len==0{return Err("masque vide".into());}let mask=b.get(d..d+len).ok_or("masque tronqué")?;frames.clear();for (i,v) in mask.iter().enumerate(){for bit in 0..8{if v&(1<<bit)!=0{frames.push(((i*8+bit)*2) as u32);}}}d+=len;if frames.len()!=n{return Err("compte du masque incohérent".into());}}
    }}
    let croissant=!frames.windows(2).any(|w|w[0]>=w[1]);
    if matches!(base,6|9|12|15|27) && frames.windows(2).any(|w|w[0]>=w[1]) {return Err("temps non croissants".into());}
    let end=d+k*n;if end>b.len(){return Err("clés tronquées".into());}
    // Familles 78 et 66 (8 octets par clé, non décodées) : alignées sur 8 octets.
    let u=if matches!(base,78|66) {8} else {match k{4|8|12=>4,2|6=>2,_=>1}};
    // Marge après les temps : au moins 2 octets (u8), 2 ou 3 (u16 : les deux existent dans le jeu, ~10 % en 3), 1 (masque),
    // complétée à l'unité. On garde celle du moule pour réencoder.
    let essais:&[usize]=if n==1{&[0]}else{match j{0=>&[2],1=>&[2,3,4],_=>&[1]}};
    let attendu=|e:usize| k*n+if n==1{u.max(2)}else{(d-p-9+e+u-1)/u*u};
    let extra=*essais.iter().find(|e|s==attendu(**e)).ok_or("taille déclarée de piste incohérente")?;
    Ok(Track{start:p,end,tag:t,size:s,frames,data:d,k,base,editable:matches!(base,3|6|9|12|15|18|21|24|27)&&croissant,extra})
}
/// Variante du format : Mirage, Unity (même pistes ; table des os en entrées de 16 octets, pas de champ taille avant les pistes),
/// ou Origins (table d'Unity, puis u16 0, u32 X, X octets, deux u32 dont le nombre de pistes, et les pistes),
/// ou Revelations (identifiants sur 32 bits : sous-objet précédé de 5 octets ; table des os en entrées de 12 octets
/// [0 u32, 76aa3c65, identifiant] ; pistes de Mirage mêlées d'éléments `fe`),
/// ou AC1 (comme Revelations, mais sous-objet précédé de son seul identifiant, 4 octets),
/// ou AC III (table des os d'Unity, pistes de Revelations : éléments `fe` compris).
#[derive(Clone,Copy,PartialEq,Debug)]
pub enum Variante { Mirage, Unity, Origins, Revelations, Ac1, Ac3 }
/// Génération AC2 (Revelations, Brotherhood) ou AC1 : mêmes en-tête, table des os et pistes.
fn gen_ac2(v:Variante)->bool{matches!(v,Variante::Revelations|Variante::Ac1)}
pub struct Model { pub bytes:Vec<u8>, pub name:String, pub duration:f32, start:usize, sub:usize, ids:Vec<u32>, tracks:Vec<Track>, sections:Vec<(u16,usize,usize)>, variante:Variante }
impl Model { pub fn codecs_non_decodes(&self)->Vec<(u8,usize)>{self.tracks.iter().filter(|t|!t.editable).map(|t|(t.tag,t.frames.len())).collect()} pub fn pistes(&self)->usize{self.tracks.len()} pub fn pistes_decodees(&self)->usize{self.tracks.iter().filter(|t|t.editable).count()} }
pub fn parse(b:Vec<u8>) -> Res<Model> { parse_variante(b, Variante::Mirage) }
/// Marque de chaque entrée de la table des os d'Unity (8 octets nuls, cette valeur, puis l'identifiant).
const OS_UNITY:[u8;4]=[0x76,0xaa,0x3c,0x65];
pub fn parse_variante(b:Vec<u8>, variante:Variante) -> Res<Model> {
    if u32at(&b,0)?!=0x0fa3067f{return Err("type d'animation incorrect".into());}
    // Longueur du nom ; bit 0x40000000 : nom chiffré (Valhalla), stocké en blocs de 16 octets.
    let brut=u32at(&b,8)?;let chiffre=brut&0x4000_0000!=0;let lg=(brut&0x3fff_ffff) as usize;
    if lg==0||lg>1024{return Err("nom invalide".into());}
    let n=if chiffre{lg.div_ceil(16)*16}else{lg};
    let octets=b.get(12..12+n).ok_or("nom tronqué")?;
    let name=if chiffre{format!("chiffre_{}",octets[..8].iter().map(|x|format!("{x:02x}")).collect::<String>())}
        else{String::from_utf8(octets.to_vec()).map_err(|_|"nom non UTF-8")?};
    let q=12+n;
    if b.get(q..q+4)!=Some(&[1,2,0,0][..]) {return Err("en-tête non reconnu".into());}
    let mut sections=vec![];
    // Compteurs en tête de table : 21 (os), puis 7, 5, 3 (unités de 4, 2, 1 octets). Certains moules n'ont pas
    // de piste à 1 octet et s'arrêtent après 5 (ex. ACE_InAir_FreeFall_Cycle) : on lit tant que le type est connu.
    // Table des compteurs : 21 (os), 9, 7, 5, 3 (unités de 8, 4, 2, 1 octets), dans cet ordre mais pas toujours toutes ;
    // elle s'arrête à la première entrée inconnue (animations faciales : 21 puis 3 seulement).
    for i in 0..5 {let p=q+14+12*i;let t=u16::from_le_bytes(b.get(p..p+2).ok_or("table tronquée")?.try_into().unwrap());let s=u32at(&b,p+2)? as usize;
        if ![21,9,7,5,3].contains(&t) || sections.iter().any(|(seen,_,_)|*seen==t) {break;} sections.push((t,s,p+2));}
    // Revelations : pas de compteur 21, le nombre d'os est lu dans la table des os.
    let count=if gen_ac2(variante) {0} else {sections.iter().find(|(t,_,_)|*t==21).ok_or("table d’os absente")?.1};
    if !gen_ac2(variante) && !(3..=400).contains(&count){return Err("nombre d'os non reconnu".into());}
    // AC1 : le sous-objet n'est précédé que de son identifiant (sans l'octet 1 d'AC2).
    let avant=match variante {Variante::Revelations=>5,Variante::Ac1=>4,_=>9};
    let mut sub_candidates=vec![];
    // Revelations : le sous-objet peut suivre le dernier compteur dès son 6e octet ; on cherche dès la table.
    let depuis=if gen_ac2(variante) {q+14} else {q+14+12*sections.len()};
    for p in depuis..b.len().saturating_sub(8) {if b.get(p..p+4)==Some(&[0x7f,6,0xa3,15][..]) && p>=avant && (variante==Variante::Ac1 || b[p-avant]==1) && u32at(&b,4)? as usize==b.len()-(p-avant){sub_candidates.push(p);}}
    if sub_candidates.len()!=1{return Err("sous-objet ambigu ou taille incorrecte".into());}let sub=sub_candidates[0]-avant;
    let duration=f32::from_bits(u32at(&b,sub_candidates[0]+4)?);if !duration.is_finite()||duration<=0.0{return Err("durée invalide".into());}
    let mut candidates=vec![];
    if gen_ac2(variante) {
        for p in sub+avant+8..b.len().saturating_sub(16) {
            let n=u32at(&b,p)? as usize;
            if !(1..=400).contains(&n) || p+4+12*n>b.len() || (0..n).any(|i|b[p+4+12*i..p+8+12*i]!=[0,0,0,0] || b[p+8+12*i..p+12+12*i]!=OS_UNITY) {continue;}
            let ids:Vec<u32>=(0..n).map(|i|u32at(&b,p+12+12*i).unwrap()).collect();
            let end=p+4+12*n;
            for st in end+4..(end+32).min(b.len()) {
                let nt=u32at(&b,st-4)? as usize; if nt!=n {continue;}
                let mut tracks=vec![];let mut pos=st;
                while pos<b.len() && tracks.len()<nt {match track_v(&b,pos,variante){Ok(t)=>{pos=t.end;tracks.push(t)},Err(_)=>break}}
                if pos==b.len()&&tracks.len()==nt{candidates.push((st,ids.clone(),tracks));}
            }
        }
    }
    if variante!=Variante::Mirage && !gen_ac2(variante) {
        for p in sub+17..b.len().saturating_sub(4+count*16) {
            if u32at(&b,p)? as usize!=count || (0..count).any(|i|b[p+4+16*i+8..p+4+16*i+12]!=OS_UNITY) {continue;}
            let ids:Vec<u32>=(0..count).map(|i|u32at(&b,p+4+16*i+12).unwrap()).collect();
            let end=p+4+16*count;
            let debuts:Vec<usize>=if variante==Variante::Origins {
                if b.get(end..end+2)!=Some(&[0,0][..]) {continue;}
                vec![end+6+u32at(&b,end+2)? as usize+8]
            } else {(end+4..(end+64).min(b.len())).collect()};
            for st in debuts {
                if st+9>b.len() {continue;}
                let nt=u32at(&b,st-4)? as usize; if nt>count || count-nt>3 || nt==0 {continue;}
                let mut tracks=vec![];let mut pos=st;
                while pos<b.len() && tracks.len()<nt {match track_v(&b,pos,variante){Ok(t)=>{pos=t.end;tracks.push(t)},Err(_)=>break}}
                if pos==b.len()&&tracks.len()==nt{candidates.push((st,ids.clone(),tracks));}
            }
        }
    }
    for p in (if variante==Variante::Mirage {sub+17} else {b.len()})..b.len().saturating_sub(4+count*4).min(8192) {
        if u32at(&b,p)? as usize!=count{continue;}
        let ids:Vec<u32>=(0..count).map(|i|u32at(&b,p+4+4*i).unwrap()).collect();
        if ids.windows(2).any(|w|w[0]>w[1]) || ids.windows(2).filter(|w|w[0]!=w[1]).count()<count/2 {continue;}
        let end=p+4+4*count;
        for st in end+12..b.len().saturating_sub(9).min(end+6000) {
            // Le mot avant la taille (63 dans les premiers moules étudiés) varie de 55 à 69 : on ne le contrôle pas.
            if u32at(&b,st-8)? as usize!=b.len()-st+4 {continue;}
            let nt=u32at(&b,st-4)? as usize; if nt>count || count-nt>3 || nt==0 {continue;}
            let mut tracks=vec![];let mut pos=st;
            while pos<b.len() && tracks.len()<nt {match track(&b,pos){Ok(t)=>{pos=t.end;tracks.push(t)},Err(_)=>break}}
            if pos==b.len()&&tracks.len()==nt{candidates.push((st,ids.clone(),tracks));}
        }
    }
    if candidates.len()!=1{return Err(format!("structure non prise en charge : {} candidats complets",candidates.len()));}
    let (start,ids,tracks)=candidates.remove(0);
    Ok(Model{bytes:b,name,duration,start,sub,ids,tracks,sections,variante})
}
/// Charnières (rotation sur Z seul) : 18 sur 7 bits, 21 sur 15 bits ; le bit haut dit si Z est la grande composante.
/// Formule du décodeur d'AC Unity (ocodec.py de venvyl), vérifiée sur les phalanges de Mirage.
const C18:f64=0.01122391689568758;const C21:f64=4.316100603318773e-05;const H:f64=0.7071067690849304;
fn charniere(base:u8,r:&[u8])->Vec<f64>{
    let (v,haut,pas)=if base==18{(r[0] as u32&127,r[0]&128!=0,C18)}else{let u=u16::from_le_bytes([r[0],r[1]]);(u as u32&32767,u&32768!=0,C21)};
    let x=v as f64*pas-H;let s=(1.-x*x).max(0.).sqrt();if haut{vec![0.,0.,s,x]}else{vec![0.,0.,x,s]}
}
fn pack_charniere(base:u8,q:&[f64])->Vec<u8>{
    // On ne garde que la rotation autour de Z (x et y sont ignorés : ce codec ne peut pas les porter).
    let (mut z,mut w)=(q[2],q[3]);let n=(z*z+w*w).sqrt().max(1e-12);z/=n;w/=n;
    let haut=z.abs()>w.abs();let (grand,petit)=if haut{(z,w)}else{(w,z)};let petit=if grand<0.{-petit}else{petit};
    if base==18{let v=((petit+H)/C18).round().clamp(0.,127.) as u8;vec![v|if haut{128}else{0}]}
    else{let v=((petit+H)/C21).round().clamp(0.,32767.) as u16;(v|if haut{32768}else{0}).to_le_bytes().to_vec()}
}
fn quat(base:u8, r:&[u8])->Vec<f64>{
    if base==18||base==21 {return charniere(base,r);}
    // 24 : les trois plus petites composantes en flottants ; la plus grande (positive) est recalculée.
    // Son indice est caché dans le dernier bit des deux premiers flottants : (bit de f0)·2 + bit de f1.
    if base==24 {let w:Vec<u32>=r.chunks_exact(4).map(|v|u32::from_le_bytes(v.try_into().unwrap())).collect();
        let idx=(((w[0]&1)<<1)|(w[1]&1)) as usize;let mut a:Vec<f64>=w.iter().map(|x|f32::from_bits(*x) as f64).collect();
        a.insert(idx,(1.-a.iter().map(|v|v*v).sum::<f64>()).max(0.).sqrt());return a;}
    let root=2f64.sqrt();let (mut a,idx)=match base {
        // 3 : trois valeurs de 4 bits (ordre inverse, comme 9) ; indice de la composante manquante dans les bits 14-15.
        3=>{let u=u16::from_le_bytes([r[0],r[1]]) as u32;((0..3).rev().map(|j|((u>>(j*4))&15) as f64/15.*root-root/2.).collect::<Vec<_>>(),(u>>14) as usize)},
        9|15=>{let (u,bits)=if base==9{(u32::from_le_bytes(r.try_into().unwrap()) as u64,10)}else{(((u32::from_le_bytes(r[0..4].try_into().unwrap()) as u64)<<32)|u32::from_le_bytes(r[4..8].try_into().unwrap()) as u64,20)};
            let mask=(1u64<<bits)-1;((0..3).rev().map(|j|((u>>(j*bits))&mask) as f64/mask as f64*root-root/2.).collect::<Vec<_>>(),(u>>(if base==9{30}else{62})) as usize)},
        12=>{let v:Vec<u16>=r.chunks_exact(2).map(|s|u16::from_le_bytes(s.try_into().unwrap())).collect();(v.iter().map(|u|(u&32767)as f64/32767.*root-root/2.).collect(),((v[0]>>15)|((v[1]>>15)<<1))as usize)},
        _=>(r.iter().map(|u|(u&127)as f64/127.*root-root/2.).collect(),((r[0]>>7)|((r[1]>>7)<<1))as usize)
    };let missing=(1.-a.iter().map(|v|v*v).sum::<f64>()).max(0.).sqrt();a.insert(idx,missing);a
}
fn values(m:&Model,t:&Track,i:usize)->Vec<f64>{let r=&m.bytes[t.data+i*t.k..t.data+(i+1)*t.k];if t.base==27{r.chunks_exact(4).map(|v|f32::from_le_bytes(v.try_into().unwrap())as f64).collect()}else{quat(t.base,r)}}
pub fn document(m:&Model)->Value{
    json!({"Format":"AC-Animations/1","Name":m.name,"Duration":m.duration,"Tracks":m.tracks.iter().enumerate().map(|(idx,t)|{
        if t.editable{let key=if t.base==27{"LocalPosition"}else{"LocalRotation"};json!({"TrackIndex":idx,"TrackID":m.ids[idx].to_string(),"codec":t.tag,"Keyframes":t.frames.iter().enumerate().map(|(i,f)|{let mut v=json!({"Frame":f});v[key]=json!(values(m,t,i));v}).collect::<Vec<_>>()})}
        else{json!({"TrackIndex":idx,"TrackID":m.ids[idx].to_string(),"codec":t.tag,"PreserveHex":hex(&m.bytes[t.start..t.end])})}
    }).collect::<Vec<_>>()})
}
fn number(v:&Value)->Res<u32>{u32::try_from(v.as_u64().ok_or("entier positif attendu")?).map_err(|_|"entier trop grand".into())}
fn vector(v:&Value,n:usize)->Res<Vec<f64>>{let a=v.as_array().ok_or("vecteur absent")?;if a.len()!=n{return Err("dimension incorrecte".into());}a.iter().map(|v|{let f=v.as_f64().ok_or("nombre attendu")?;if !f.is_finite(){Err("nombre non fini".into())}else{Ok(f)}}).collect()}
fn pack_quat(base:u8, mut q:Vec<f64>)->Res<Vec<u8>>{
    let norm=q.iter().map(|v|v*v).sum::<f64>().sqrt();if (norm-1.).abs()>0.02{return Err("rotation non unitaire (tolérance 0,02)".into());}for x in &mut q{*x/=norm;}
    if base==18||base==21 {return Ok(pack_charniere(base,&q));}
    if base==24 {let idx=(0..4).max_by(|a,b|q[*a].abs().total_cmp(&q[*b].abs())).unwrap();if q[idx]<0.{for x in &mut q{*x = -*x;}}q.remove(idx);
        let mut w:Vec<u32>=q.iter().map(|x|(*x as f32).to_bits()).collect();w[0]=(w[0]&!1)|((idx as u32>>1)&1);w[1]=(w[1]&!1)|(idx as u32&1);
        return Ok(w.iter().flat_map(|x|x.to_le_bytes()).collect());}
    let idx=(0..4).max_by(|a,b|q[*a].abs().total_cmp(&q[*b].abs())).unwrap();if q[idx]<0.{for x in &mut q{*x = -*x;}}
    q.remove(idx);let bits=match base{3=>4,6=>7,9=>10,12=>15,15=>20,_=>return Err("rotation inconnue".into())};let max=(1u64<<bits)-1;
    let f:Vec<u64>=q.iter().map(|v|((v/2f64.sqrt()+0.5)*max as f64).round().clamp(0.,max as f64)as u64).collect();
    Ok(match base{
        3=>((f[2]|(f[1]<<4)|(f[0]<<8)|((idx as u64)<<14)) as u16).to_le_bytes().to_vec(),
        6=>vec![(f[0]|(((idx&1)as u64)<<7))as u8,(f[1]|(((idx>>1)as u64)<<7))as u8,f[2]as u8],
        12=>[f[0]|(((idx&1)as u64)<<15),f[1]|(((idx>>1)as u64)<<15),f[2]].iter().flat_map(|x|(*x as u16).to_le_bytes()).collect(),
        9=>(f[2]|(f[1]<<10)|(f[0]<<20)|((idx as u64)<<30)).to_le_bytes()[..4].to_vec(),
        _=>{let u=f[2]|(f[1]<<20)|(f[0]<<40)|((idx as u64)<<62);[(u>>32)as u32,u as u32].iter().flat_map(|x|x.to_le_bytes()).collect()}
    })
}
fn unit(t:&Track)->usize{match t.k{4|8|12=>4,2|6=>2,_=>1}}
pub fn encode(m:&Model,v:&Value)->Res<Vec<u8>>{
    let original=document(m);
    if v["Format"]!=original["Format"] || v["Name"]!=original["Name"] || v["Duration"]!=original["Duration"] {return Err("format, nom et durée doivent rester ceux du moule".into());}
    let ts=v["Tracks"].as_array().ok_or("Tracks absent")?;if ts.len()!=m.tracks.len(){return Err("nombre de pistes modifié".into());}
    let mut body=vec![];let mut delta=[0i64;3];
    for (idx,(t,j)) in m.tracks.iter().zip(ts).enumerate(){
        if j["TrackIndex"]!=json!(idx)||j["TrackID"]!=json!(m.ids[idx].to_string()){return Err(format!("piste {idx} : ordre ou identifiant modifié"));}
        if j==&original["Tracks"][idx]{body.extend_from_slice(&m.bytes[t.start..t.end]);continue;}
        // AC III / Revelations : un renvoi `fe` peut devenir une piste en clair (rotation, temps u8 ou u16).
        let depuis_fe=t.tag==0xfe;
        if !t.editable && !depuis_fe {return Err(format!("piste {idx} : codec opaque, modification interdite"));}
        if j.get("PreserveHex").is_some(){return Err("PreserveHex interdit pour une piste éditable".into());}
        let tag=u8::try_from(number(&j["codec"])?).map_err(|_|"codec trop grand")?;
        let (base,k,mode)=family_v(tag,m.variante).ok_or("codec inconnu")?;
        if depuis_fe && !(matches!(base,6|9|12|15) && mode<2) {return Err(format!("piste {idx} : un renvoi fe ne devient qu'une rotation 6/9/12/15 à temps u8 ou u16"));}
        if base!=t.base && !depuis_fe {return Err("changer de famille de codec n'est pas pris en charge".into());}
        let keys=j["Keyframes"].as_array().ok_or("Keyframes absent")?;let n=keys.len();if n==0||n>65536{return Err("nombre de clés invalide".into());}
        let frames:Vec<u32>=keys.iter().map(|k|number(&k["Frame"])).collect::<Res<_>>()?;
        if frames.windows(2).any(|w|w[0]>=w[1])||frames[0]!=0{return Err("temps strictement croissants, première image 0 exigée".into());}
        let limit=((m.duration as f64)*60.).round() as u32+2;
        if *frames.last().unwrap()>limit{return Err("une clé dépasse la durée du moule".into());}
        // AC III : un bit de masque vaut deux fois plus de temps (les masques des originaux s'arrêtent à la mi-durée décodée) ;
        // au-delà, le jeu lit hors de l'animation et finit par planter (essai du 8 déc. 2026).
        if m.variante==Variante::Ac3 && mode==2 && n>1 && *frames.last().unwrap()>limit/2 {return Err("AC III : un masque ne dépasse pas la mi-durée (une image de masque vaut deux images)".into());}
        let mut times=vec![];
        if n>1{match mode{
            0=>for f in &frames[1..]{times.push(u8::try_from(*f).map_err(|_|"temps >255 : utiliser le codec u16 de la même famille")?);},
            1=>for f in &frames[1..]{times.extend_from_slice(&u16::try_from(*f).map_err(|_|"temps >65535")?.to_le_bytes());},
            _=>{if frames.iter().any(|f|f%2!=0){return Err("le masque exige des images paires".into());}let len=(*frames.last().unwrap()as usize/2)/8+1;if len>63{return Err("masque >63 octets".into());}
                // Les bits hauts restent ceux du moule ; leur sens n'est pas établi.
                if t.tag%3!=2 || t.frames.len()==1{return Err("création d'un nouveau format de masque non prise en charge".into());}
                times.push((m.bytes[t.start+9]&0xc0)|len as u8);times.resize(len+1,0);for f in &frames{times[1+(*f as usize/2)/8]|=1<<((*f/2)%8);}}
        }}
        let mut data=vec![];let field=match base{27=>"LocalPosition",51=>"Raw",_=>"LocalRotation"};
        for (i,key) in keys.iter().enumerate(){
            if base==51 {
                let raw=key["Raw"].as_str().ok_or("Raw absent")?;
                if raw.len()!=2 {return Err("Raw doit contenir un octet".into());}
                data.push(u8::from_str_radix(raw,16).map_err(|_|"Raw invalide")?);continue;
            }
            let val=vector(&key[field],if base==27{3}else{4})?;
            // Préserve les bits réservés et la quantification quand la valeur ne change pas.
            if base==t.base && t.editable && i<t.frames.len() && key[field]==original["Tracks"][idx]["Keyframes"][i][field] {data.extend_from_slice(&m.bytes[t.data+i*k..t.data+(i+1)*k]);}
            else if base==27{for x in val{let f=x as f32;if !f.is_finite(){return Err("position hors f32".into());}data.extend_from_slice(&f.to_le_bytes());}}
            else{data.extend_from_slice(&pack_quat(base,val)?);}
        }
        // Familles 78 et 66 (8 octets par clé, non décodées) : alignées sur 8 octets.
    let u=if matches!(base,78|66) {8} else {match k{4|8|12=>4,2|6=>2,_=>1}};let overhead=if n==1{u.max(2)}else{let extra=match mode{0=>2,1=>if depuis_fe{2}else{t.extra},_=>1};(times.len()+extra+u-1)/u*u};
        let size=data.len()+overhead;
        // Sans compteur 3 dans le moule, les pistes à 1 octet sont comptées dans le compteur 5, en demi-unités arrondies au-dessus.
        let sans3=!m.sections.iter().any(|(t,_,_)|*t==3);
        let unites=|sz:usize,un:usize|->(usize,i64){match un{4=>(0,(sz/4) as i64),2=>(1,(sz/2) as i64),_=>if sans3{(1,((sz+1)/2) as i64)}else{(2,sz as i64)}}};
        let (sl,v)=unites(size,u);delta[sl]+=v;let (sl,v)=unites(t.size,unit(t));delta[sl]-=v;
        body.push(tag);body.extend_from_slice(&(size as u32).to_le_bytes());body.extend_from_slice(&(n as u32).to_le_bytes());body.extend(times);body.extend(data);
    }
    let mut out=m.bytes[..m.start].to_vec();out.extend(body);
    let len=out.len();put(&mut out,4,len-m.sub)?;if m.variante==Variante::Mirage{put(&mut out,m.start-8,len-m.start+4)?;}
    for (i,d) in delta.iter().enumerate(){let Some(&(_,old,pos))=m.sections.iter().find(|(t,_,_)|*t==[7,5,3][i]) else { if *d==0 {continue;} return Err("compteur absent du moule (pistes à 1 octet ajoutées)".into()); };let new=old as i64+d;if new<0{return Err("compteur négatif".into());}put(&mut out,pos,new as usize)?;}
    let parsed=parse_variante(out.clone(),m.variante)?;if parsed.tracks.len()!=m.tracks.len(){return Err("relecture incohérente".into());}Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nouveaux_codecs_aller_retour() {
        let proche=|a:&[f64],b:&[f64],tol:f64| a.iter().zip(b).all(|(x,y)|(x-y).abs()<tol) || a.iter().zip(b).all(|(x,y)|(x+y).abs()<tol);
        for (base,raw,tol) in [(3u8,vec![0x79,0xc7],0.1),(18,vec![0x9a],0.02),(18,vec![0x1a],0.02),(21,vec![0x34,0x92],0.001),(24,[0x3effffffu32,0x3efffffe,0xbf000000].iter().flat_map(|x|x.to_le_bytes()).collect(),1e-6)] {
            let q=quat(base,&raw);
            let r=pack_quat(base,q.clone()).unwrap();
            assert_eq!(r.len(),raw.len());
            assert!(proche(&quat(base,&r),&q,tol),"codec {base} : {:?} -> {:?}",q,quat(base,&r));
        }
    }
    #[test]
    fn rotations_aller_retour() {
        for base in [6,9,12,15] {for seed in 0..200 {
            let mut q:Vec<f64>=(0..4).map(|i|((seed*13+i*7+1)as f64).sin()).collect();let norm=q.iter().map(|x|x*x).sum::<f64>().sqrt();for x in &mut q{*x/=norm;}
            let packed=pack_quat(base,q.clone()).unwrap();let got=quat(base,&packed);
            let dot=q.iter().zip(got).map(|(a,b)|a*b).sum::<f64>().abs();
            let bound=match base {6=>0.001,9=>0.00002,12=>0.0000001,_=>0.000000001};assert!(1.-dot<bound,"codec {base} : {dot}");
        }}
    }
    #[test]
    fn donnees_invalides() {
        assert!(pack_quat(9,vec![0.;4]).is_err());
        assert!(vector(&json!([1,2]),3).is_err());
        assert!(number(&json!(-1)).is_err());
        for n in 0..64{assert!(parse(vec![0;n]).is_err());}
    }
    #[test]
    fn temps_et_tailles() {
        let b=[9,12,0,0,0,2,0,0,0,4,0,0,0,0,0,0,0,0];
        let t=track(&b,0).unwrap();assert_eq!(t.frames,vec![0,4]);assert_eq!(t.end,b.len());
        assert!(track(&b[..b.len()-1],0).is_err());
        let b=[11,12,0,0,0,2,0,0,0,0x41,3,0,0,0,0,0,0,0,0];
        assert_eq!(track(&b,0).unwrap().frames,vec![0,2]);
    }
}
