//! Local QR encoding and decoding. QR carries the same v3 JSON as .pfor.
use super::*;
use image::{GrayImage, Luma};
use qrcode::{QrCode, EcLevel, Color};
use std::io::Cursor;
pub const MAX_IMAGE_FILE:u64=24*1024*1024;
const MAX_DIM:u32=8192;
const MAX_PIXELS:u64=24_000_000;

pub fn validate(text:&str)->Result<String>{
    let invite=parse_invite(text.trim())?;
    Ok(serde_json::to_string(&invite)?)
}
pub fn validate_peer(text:&str,role:Role)->Result<String>{
    let invite=parse_invite(text.trim())?;
    ensure!(invite.role!=role,"QR содержит приглашение с той же ролью. Один участник отправляет, другой получает.");
    Ok(serde_json::to_string(&invite)?)
}
pub fn render(text:&str)->Result<GrayImage>{
    let compact=validate(text)?;
    let code=QrCode::with_error_correction_level(compact.as_bytes(),EcLevel::M)
        .map_err(|_|anyhow!("Приглашение не помещается в QR. Используйте .pfor."))?;
    let width=code.width() as u32;
    let scale=6;
    let size=(width+8)*scale;
    let mut img=GrayImage::from_pixel(size,size,Luma([255]));
    for (i,color) in code.to_colors().iter().enumerate(){
        if *color==Color::Dark {
            let x=((i as u32%width)+4)*scale;
            let y=((i as u32/width)+4)*scale;
            for yy in y..y+scale {for xx in x..x+scale {img.put_pixel(xx,yy,Luma([0]));}}
        }
    }
    Ok(img)
}
pub fn png(text:&str)->Result<Vec<u8>>{
    let mut out=Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(render(text)?).write_to(&mut out,image::ImageFormat::Png)?;
    Ok(out.into_inner())
}
fn size_ok(w:u32,h:u32)->bool{w>0&&h>0&&w<=MAX_DIM&&h<=MAX_DIM&&u64::from(w)*u64::from(h)<=MAX_PIXELS}
pub fn decode_gray(img:GrayImage,role:Role)->Result<String>{
    ensure!(size_ok(img.width(),img.height()),"Слишком большое изображение QR");
    let mut found=Vec::new();
    // Full resolution first: dense QR codes may occupy only part of a screenshot.
    let mut prepared=rqrr::PreparedImage::prepare(img);
    for grid in prepared.detect_grids().into_iter().take(32){
        if let Ok((_,value))=grid.decode(){
            if let Ok(valid)=validate_peer(&value,role){
                if !found.contains(&valid){found.push(valid);}
            }
        }
    }
    match found.len(){1=>Ok(found.remove(0)),0=>bail!("Не найден корректный QR-приглашение другого участника"),_=>bail!("На изображении несколько приглашений. Оставьте один QR.")}
}
pub fn decode_file(path:&Path,role:Role)->Result<String>{
    ensure!(std::fs::metadata(path)?.len()<=MAX_IMAGE_FILE,"Изображение больше 24 МБ");
    let mut reader=image::ImageReader::open(path)?.with_guessed_format()?;
    let mut limits=image::Limits::default();
    limits.max_image_width=Some(MAX_DIM);limits.max_image_height=Some(MAX_DIM);limits.max_alloc=Some(100*1024*1024);
    reader.limits(limits);
    let img=reader.decode().context("Не удалось открыть изображение")?;
    ensure!(size_ok(img.width(),img.height()),"Слишком большое изображение QR");
    decode_gray(img.to_luma8(),role)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn roundtrip_and_role(){
        let s=Session::create(Role::Receive,false,0,"127.0.0.1:12345","").unwrap();
        let text=s.configuration().unwrap();
        let png=png(&text).unwrap();
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("qr.png");std::fs::write(&path,png).unwrap();
        assert_eq!(decode_file(&path,Role::Send).unwrap(),validate(&text).unwrap());
        assert!(decode_file(&path,Role::Receive).is_err());
        assert!(validate("https://example.com").is_err());
    }
    #[test]fn max_candidate_roundtrip(){
        let mut s=Session::create(Role::Receive,false,0,"127.0.0.1:12345","").unwrap();
        s.invite.candidates=(1..=12).map(|i|format!("[2001:db8:1234:5678:abcd:ef01:2345:{i:x}]:65535").parse().unwrap()).collect();
        let text=s.configuration().unwrap();
        let img=render(&text).unwrap();
        assert_eq!(decode_gray(img,Role::Send).unwrap(),validate(&text).unwrap());
    }
}
