//! List only app-named files; deletion never follows symlinks and locks partials.
use super::*;
#[derive(Clone,Serialize)]
pub struct Entry{pub name:String,pub title:String,pub bytes:u64,pub partial:bool}
fn partial_id(name:&str)->Option<&str>{
    let id=name.strip_prefix(".perforator-")?.strip_suffix(".part")?;
    (id.len()==64&&id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))).then_some(id)
}
fn sidecar(dir:&Path,id:&str)->PathBuf{dir.join(format!(".perforator-{id}.name"))}
pub(crate) fn remember_name(dir:&Path,id:&str,name:&str)->Result<()>{
    use std::io::Write;
    let mut f=tempfile::NamedTempFile::new_in(dir)?;f.write_all(name.as_bytes())?;
    f.persist(sidecar(dir,id)).map_err(|e|e.error)?;Ok(())
}
pub fn list(dir:&Path)->Result<Vec<Entry>>{
    let entries=match std::fs::read_dir(dir){Ok(v)=>v,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(Vec::new()),Err(e)=>return Err(e.into())};
    let mut out=Vec::new();
    for entry in entries.flatten().take(20_000){
        let name=entry.file_name().to_string_lossy().into_owned();
        let id=partial_id(&name);
        if id.is_none()&&!name.starts_with("PF_"){continue;}
        let Ok(meta)=std::fs::symlink_metadata(entry.path())else{continue;};if !meta.is_file()||meta.file_type().is_symlink(){continue;}
        let title=if let Some(id)=id{
            let p=sidecar(dir,id);
            std::fs::symlink_metadata(&p).ok().filter(|m|m.is_file()&&!m.file_type().is_symlink()&&m.len()<=1024)
                .and_then(|_|std::fs::read_to_string(p).ok()).filter(|s|s.starts_with("PF_")&&!s.chars().any(char::is_control))
                .map(|s|s.trim_start_matches("PF_").to_owned()).unwrap_or_else(||format!("Незавершённый · {}",&id[..10]))
        }else{name.trim_start_matches("PF_").to_owned()};
        let partial=id.is_some();out.push(Entry{name,title,bytes:meta.len(),partial});
    }
    out.sort_by(|a,b|b.partial.cmp(&a.partial).then(a.title.cmp(&b.title)));Ok(out)
}
pub fn delete(dir:&Path,name:&str)->Result<()>{
    ensure!(!name.contains('/')&&!name.contains('\\')&&!name.chars().any(char::is_control),"Недопустимое имя");
    let id=partial_id(name);
    ensure!(id.is_some()||name.starts_with("PF_"),"Это не файл Перфоратора");
    let path=dir.join(name);let meta=std::fs::symlink_metadata(&path)?;
    ensure!(meta.is_file()&&!meta.file_type().is_symlink(),"Не обычный файл");
    if let Some(id)=id{
        let lp=dir.join(format!(".perforator-{id}.lock"));
        if let Ok(m)=std::fs::symlink_metadata(&lp){ensure!(m.is_file()&&!m.file_type().is_symlink(),"Некорректная блокировка");}
        let lock=std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(lp)?;
        fs2::FileExt::try_lock_exclusive(&lock).context("Файл сейчас принимается")?;
        std::fs::remove_file(path)?;let _=std::fs::remove_file(sidecar(dir,id));drop(lock);
    }else{std::fs::remove_file(path)?;}
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn only_app_files_and_locked_partial(){
        let d=tempfile::tempdir().unwrap();let id="a".repeat(64);let part=format!(".perforator-{id}.part");let dir=d.path();
        std::fs::write(dir.join(&part),b"abc").unwrap();std::fs::write(dir.join("private.txt"),b"keep").unwrap();
        remember_name(dir,&id,"PF_Archive.rar").unwrap();
        let rows=list(dir).unwrap();assert_eq!(rows.len(),1);assert_eq!(rows[0].title,"Archive.rar");
        assert!(delete(dir,"private.txt").is_err());delete(dir,&part).unwrap();assert!(dir.join("private.txt").exists());
    }
}
