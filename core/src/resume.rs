//! Protocol v3. Content-addressed persistent partials, bounded block manifest,
//! authenticated transport, complete re-read before no-clobber publication.
use super::*;
use tokio::io::AsyncSeekExt;
use std::io::SeekFrom;

pub(crate) const BLOCK:usize=4*1024*1024;
const MAX_BLOCKS:u64=1_048_576; // 4 TiB, at most 32 MiB of manifest.
const LONG:Duration=Duration::from_secs(1800);
#[derive(Debug)]
pub(crate) struct Fatal(String);
impl std::fmt::Display for Fatal{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{write!(f,"{}",self.0)}}
impl std::error::Error for Fatal{}
fn fatal(message:impl Into<String>)->anyhow::Error{Fatal(message.into()).into()}
fn disk<T,E:std::fmt::Display>(r:std::result::Result<T,E>,stage:&str)->Result<T>{r.map_err(|e|fatal(format!("{stage}: {e}")))}
#[derive(Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest{name:String,size:u64,hash:[u8;32],blocks:u32}
fn count(size:u64)->u64{size/BLOCK as u64+u64::from(size%BLOCK as u64!=0)}
fn offset_valid(size:u64,offset:u64)->bool{offset<=size&&(offset==size||offset%BLOCK as u64==0)}
pub(crate) struct Source{path:PathBuf,manifest:Manifest,hashes:Vec<[u8;32]>,#[cfg(target_os="android")] descriptor:Option<std::fs::File>}
impl Source{
    pub async fn prepare(path:&Path,report:&Reporter)->Result<Self>{
        let f=disk(tokio::fs::File::open(path).await,"Открытие исходника")?;
        Self::prepare_open(path,f,report).await
    }
    #[cfg(target_os="android")]
    pub async fn prepare_descriptor(path:&Path,file:&std::fs::File,report:&Reporter)->Result<Self>{
        let owned=disk(file.try_clone(),"Дублирование дескриптора")?;
        let mut source=Self::prepare_open(path,tokio::fs::File::from_std(owned),report).await?;
        source.descriptor=Some(disk(file.try_clone(),"Сохранение дескриптора")?);
        Ok(source)
    }
    async fn prepare_open(path:&Path,mut f:tokio::fs::File,report:&Reporter)->Result<Self>{
        f.set_max_buf_size(BLOCK);
        let meta=disk(f.metadata().await,"Размер исходника")?;
        if !meta.is_file()||count(meta.len())>MAX_BLOCKS{return Err(fatal("Нужен обычный файл размером не более 4 ТиБ"));}
        #[cfg(target_os="android")] disk(f.seek(SeekFrom::Start(0)).await,"Позиция исходника")?;
        let size=meta.len();let mut left=size;let mut full=blake3::Hasher::new();
        let mut hashes=Vec::with_capacity(count(size) as usize);let mut buf=vec![0;BLOCK];let mut last=Instant::now();
        report(format!("Подготовка исходника: BLAKE3 файла и блоков по 4 МиБ ({})",progress::format_bytes(size)));
        while left>0{
            let n=left.min(BLOCK as u64) as usize;
            disk(f.read_exact(&mut buf[..n]).await,"Чтение исходника")?;
            full.update(&buf[..n]);hashes.push(*blake3::hash(&buf[..n]).as_bytes());left-=n as u64;
            if last.elapsed()>=Duration::from_secs(1){report(format!("Подготовка: {} / {}",progress::format_bytes(size-left),progress::format_bytes(size)));last=Instant::now();}
        }
        if disk(f.metadata().await,"Размер исходника")?.len()!=size{return Err(fatal("Исходный файл изменился"));}
        Ok(Self{path:path.to_path_buf(),manifest:Manifest{name:path.file_name().and_then(|x|x.to_str()).unwrap_or("file").into(),size,hash:*full.finalize().as_bytes(),blocks:hashes.len() as u32},hashes,#[cfg(target_os="android")] descriptor:None})
    }
}
async fn read_exact(rx:&mut quinn::RecvStream,mut data:&mut[u8])->Result<()>{
    while !data.is_empty(){
        let n=timeout(DATA_STALL,rx.read(data)).await.context("90 с без новых данных")??.context("Поток завершён раньше времени")?;
        ensure!(n>0,"Пустой фрагмент");data=&mut data[n..];
    }
    Ok(())
}
pub(crate) async fn send(source:&Source,tx:&mut quinn::SendStream,rx:&mut quinn::RecvStream,conn:&quinn::Connection,speed:SpeedSettings,failures:u32,report:&Reporter)->Result<Option<f64>>{
    let h=&source.manifest;
    report(format!("PF_FILE:{}",safe_name(&h.name)));
    #[cfg(target_os="android")]
    let mut f=if let Some(file)=source.descriptor.as_ref(){
        tokio::fs::File::from_std(disk(file.try_clone(),"Дублирование дескриптора")?)
    }else{disk(tokio::fs::File::open(&source.path).await,"Открытие исходника")?};
    #[cfg(not(target_os="android"))]
    let mut f=disk(tokio::fs::File::open(&source.path).await,"Открытие исходника")?;
    f.set_max_buf_size(BLOCK);
    if disk(f.metadata().await,"Размер исходника")?.len()!=h.size{return Err(fatal("Исходный файл изменился; создайте новый сеанс"));}
    let json=serde_json::to_vec(h)?;
    if json.len()>8192{return Err(fatal("Слишком длинное имя файла"));}
    write_data(tx,&(json.len() as u32).to_be_bytes()).await?;
    write_data(tx,&json).await?;
    let mut packed=Vec::with_capacity(32*1024);
    for group in source.hashes.chunks(1024){
        packed.clear();for hash in group{packed.extend_from_slice(hash);}
        write_data(tx,&packed).await?;
    }
    report("Получатель проверяет сохранённые блоки…".into());
    let mut bytes=[0u8;8];timeout(LONG,rx.read_exact(&mut bytes)).await.context("Ожидание проверки сохранённых блоков")??;
    let offset=u64::from_be_bytes(bytes);
    if !offset_valid(h.size,offset){return Err(fatal("Некорректная позиция докачки"));}
    disk(f.seek(SeekFrom::Start(offset)).await,"Позиция исходника")?;
    let started=Instant::now();let delivered=std::sync::atomic::AtomicU64::new(offset);
    let mut meter=progress::Meter::new_at(h.size,offset);
    meter.emit(offset,if offset>0{"Докачка: проверенные блоки"}else{"Подтверждено получателем"},false,report);
    let sending=async{
        let mut buf=vec![0;BLOCK];let mut pos=offset;
        let mut pacer=pacing::Pacer::new(conn,speed,failures);
        while pos<h.size{
            let n=(h.size-pos).min(BLOCK as u64) as usize;
            disk(f.read_exact(&mut buf[..n]).await,"Чтение исходника")?;
            if verify_hash(&source.hashes[(pos/BLOCK as u64) as usize],&blake3::hash(&buf[..n])).is_err(){
                return Err(fatal("Исходный файл изменился после подготовки; начните новый сеанс"));
            }
            if let Some(pacer)=pacer.as_mut(){
                for chunk in buf[..n].chunks(pacing::CHUNK){
                    pacer.wait(chunk.len(),conn,true,delivered.load(Ordering::Relaxed).saturating_sub(offset),report).await;
                    write_data(tx,chunk).await?;
                }
            }else{write_data(tx,&buf[..n]).await?;}
            pos+=n as u64;
        }
        if disk(f.metadata().await,"Размер исходника")?.len()!=h.size{return Err(fatal("Размер исходника изменился"));}
        tx.finish()?;
        Ok::<(),anyhow::Error>(())
    };
    let receiving=async{
        let mut last=offset;
        loop{
            let mut marker=[0u8;1];
            // Heartbeats/ACKs while receiving; allow long final disk verification.
            timeout(LONG,rx.read_exact(&mut marker)).await.context("Ожидание подтверждения получателя")??;
            match marker[0]{
                3=>{ensure!(last==h.size,"Преждевременное подтверждение");break;},
                4=>{
                    let mut bytes=[0u8;8];read_exact(rx,&mut bytes).await?;
                    let done=u64::from_be_bytes(bytes);
                    ensure!(done>=last&&offset_valid(h.size,done),"Неверный подтверждённый объём");
                    last=done;delivered.store(done,Ordering::Relaxed);
                    meter.emit(done,if done==h.size{"Проверка BLAKE3 файла на диске"}else{"Подтверждено получателем"},false,report);
                },
                _=>bail!("Неверный ответ получателя"),
            }
        }
        Ok::<(),anyhow::Error>(())
    };
    tokio::pin!(sending,receiving);
    tokio::select!{
        r=&mut sending=>{r?;receiving.await?;},
        r=&mut receiving=>{r?;sending.await?;}
    }
    progress::Meter::complete_from(h.size,offset,started,report);
    report("Файл сохранён получателем и полностью проверен BLAKE3".into());
    let transferred=h.size.saturating_sub(offset);
    Ok((transferred>=32*1024*1024).then(||transferred as f64/started.elapsed().as_secs_f64().max(0.001)/1e6))
}
fn regular_or_missing(path:&Path)->Result<()>{
    match std::fs::symlink_metadata(path){
        Ok(m) if m.is_file()&&!m.file_type().is_symlink()=>Ok(()),
        Ok(_)=>Err(fatal("Путь частичного или готового файла не является обычным файлом")),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),
        Err(e)=>Err(fatal(format!("Проверка пути: {e}"))),
    }
}
async fn open_partial(path:&Path)->Result<tokio::fs::File>{
    regular_or_missing(path)?;
    let f=disk(tokio::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path).await,"Открытие частичного файла")?;
    Ok(f)
}
async fn recover_prefix(f:&mut tokio::fs::File,h:&Manifest,hashes:&[[u8;32]],report:&Reporter)->Result<u64>{
    let length=disk(f.metadata().await,"Размер частичного файла")?.len();
    let limit=length.min(h.size);let mut pos=0u64;let mut buf=vec![0;BLOCK];let mut last=Instant::now();
    disk(f.seek(SeekFrom::Start(0)).await,"Позиция частичного файла")?;
    while pos<limit{
        let n=(h.size-pos).min(BLOCK as u64) as usize;
        if limit-pos<n as u64{break;}
        disk(f.read_exact(&mut buf[..n]).await,"Проверка сохранённого блока")?;
        if verify_hash(&hashes[(pos/BLOCK as u64) as usize],&blake3::hash(&buf[..n])).is_err(){break;}
        pos+=n as u64;
        if last.elapsed()>=Duration::from_secs(1){report(format!("Проверяем докачку: {}",progress::format_bytes(pos)));last=Instant::now();}
    }
    // Drop an incomplete or damaged suffix; no unverified bytes are reused.
    if length!=pos{disk(f.set_len(pos).await,"Удаление непроверенного хвоста")?;}
    disk(f.seek(SeekFrom::Start(pos)).await,"Позиция докачки")?;
    Ok(pos)
}
async fn full_hash(f:&mut tokio::fs::File,size:u64,report:&Reporter)->Result<blake3::Hash>{
    if disk(f.metadata().await,"Проверка размера файла")?.len()!=size{return Err(fatal("Размер файла не совпал"));}
    disk(f.seek(SeekFrom::Start(0)).await,"Повторное чтение файла")?;
    let mut buf=vec![0;BLOCK];let mut left=size;let mut hasher=blake3::Hasher::new();let mut last=Instant::now();
    while left>0{
        let n=left.min(BLOCK as u64) as usize;
        disk(f.read_exact(&mut buf[..n]).await,"Повторное чтение файла")?;
        hasher.update(&buf[..n]);left-=n as u64;
        if last.elapsed()>=Duration::from_secs(1){report(format!("Проверка файла на диске: {} / {}",progress::format_bytes(size-left),progress::format_bytes(size)));last=Instant::now();}
    }
    if disk(f.metadata().await,"Проверка размера файла")?.len()!=size{return Err(fatal("Размер файла изменился"));}
    Ok(hasher.finalize())
}
fn publish(part:&Path,target:&Path)->Result<()>{
    let mut tmp=disk(tempfile::TempPath::try_from_path(part.to_path_buf()),"Подготовка сохранения")?;
    // Even on a no-clobber error, the persistent partial must not be deleted.
    tmp.disable_cleanup(true);
    match tmp.persist_noclobber(target){
        Ok(())=>Ok(()),
        Err(mut e)=>{e.path.disable_cleanup(true);Err(fatal(format!("Сохранение без перезаписи: {}",e.error)))}
    }
}
pub(crate) async fn receive(dir:&Path,tx:&mut quinn::SendStream,rx:&mut quinn::RecvStream,conn:&quinn::Connection,interrupt:&mut Option<u64>,report:&Reporter)->Result<PathBuf>{
    let mut len=[0u8;4];read_exact(rx,&mut len).await?;let len=u32::from_be_bytes(len) as usize;
    if !(1..=8192).contains(&len){return Err(fatal("Неверный заголовок файла"));}
    let mut data=vec![0;len];read_exact(rx,&mut data).await?;
    let h:Manifest=serde_json::from_slice(&data).map_err(|e|fatal(format!("Неверный манифест: {e}")))?;
    if count(h.size)>MAX_BLOCKS||u64::from(h.blocks)!=count(h.size){return Err(fatal("Неверное число блоков"));}
    let mut hashes=Vec::with_capacity(h.blocks as usize);let mut packed=vec![0;32*1024];
    while hashes.len()<h.blocks as usize{
        let n=(h.blocks as usize-hashes.len()).min(1024);
        read_exact(rx,&mut packed[..n*32]).await?;
        for hash in packed[..n*32].chunks_exact(32){hashes.push(<[u8;32]>::try_from(hash).unwrap());}
    }
    if !dir.is_dir(){return Err(fatal("Папка назначения не существует"));}
    let target=dir.join(safe_name(&h.name));
    report(format!("PF_FILE:{}",safe_name(&h.name)));
    let id=blake3::Hash::from_bytes(h.hash).to_hex().to_string();
    let part=dir.join(format!(".perforator-{id}.part"));
    let lock_path=dir.join(format!(".perforator-{id}.lock"));
    regular_or_missing(&lock_path)?;
    let lock=disk(std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&lock_path),"Открытие блокировки докачки")?;
    disk(fs2::FileExt::try_lock_exclusive(&lock),"Файл уже принимается другим сеансом")?;
    regular_or_missing(&target)?;
    // The final ACK may have been lost after publication. Recognize an identical
    // completed file, but never replace an existing different file.
    if target.exists(){
        let mut f=disk(tokio::fs::File::open(&target).await,"Проверка существующего файла")?;f.set_max_buf_size(BLOCK);
        let actual=full_hash(&mut f,h.size,report).await?;
        if verify_hash(&h.hash,&actual).is_err(){return Err(fatal("Файл с таким именем уже существует и отличается; выберите другую папку"));}
        write_data(tx,&h.size.to_be_bytes()).await?;
        let mut extra=[0];ensure!(timeout(DATA_STALL,rx.read(&mut extra)).await??.is_none(),"Лишние данные");
        finish_verified(tx,h.size,h.size,Instant::now(),report).await?;
        return Ok(target);
    }
    let _=storage::remember_name(dir,&id,&safe_name(&h.name));
    let mut f=open_partial(&part).await?;f.set_max_buf_size(BLOCK);
    report("Проверяем ранее сохранённые блоки…".into());
    let offset=recover_prefix(&mut f,&h,&hashes,report).await?;
    write_data(tx,&offset.to_be_bytes()).await?;
    let started=Instant::now();let mut meter=progress::Meter::new_at(h.size,offset);
    meter.emit(offset,if offset>0{"Докачка: проверенные блоки"}else{"Получение"},false,report);
    let mut pos=offset;let mut buf=vec![0;BLOCK];let mut last_sync=offset;
    while pos<h.size{
        let n=(h.size-pos).min(BLOCK as u64) as usize;
        let mut filled=0usize;
        while filled<n{
            let got={
                let read=timeout(DATA_STALL,rx.read(&mut buf[filled..n]));tokio::pin!(read);
                loop{
                    tokio::select!{
                        r=&mut read=>break r.context("90 с без данных блока")??.context("Неполный блок")?,
                        _=tokio::time::sleep_until(meter.next_update())=>{
                            meter.emit(pos,"Получение проверенных блоков",false,report);
                            progress_ack(tx,pos).await?;
                        }
                    }
                }
            };
            ensure!(got>0,"Пустой фрагмент");filled+=got;
        }
        verify_hash(&hashes[(pos/BLOCK as u64) as usize],&blake3::hash(&buf[..n])).context("Повреждённый блок, будет повторён")?;
        disk(f.write_all(&buf[..n]).await,"Запись проверенного блока")?;
        disk(f.flush().await,"Сброс буфера блока")?;
        pos+=n as u64;
        if pos-last_sync>=32*1024*1024||pos==h.size{
            disk(f.sync_data().await,"Синхронизация частичного файла")?;last_sync=pos;
        }
        meter.emit(pos,"Получение проверенных блоков",false,report);
        progress_ack(tx,pos).await?;
        if interrupt.is_some_and(|n|pos>=n){
            *interrupt=None;conn.close(17u32.into(),b"test disconnect");bail!("Тестовый обрыв после сохранения блока");
        }
    }
    let mut extra=[0];ensure!(timeout(DATA_STALL,rx.read(&mut extra)).await??.is_none(),"Лишние данные в потоке");
    disk(f.sync_all().await,"Синхронизация полного файла")?;
    meter.emit(h.size,"Повторная проверка BLAKE3 файла на диске",false,report);
    let actual=full_hash(&mut f,h.size,report).await?;
    if verify_hash(&h.hash,&actual).is_err(){return Err(fatal("Итоговый BLAKE3 не совпал; файл не опубликован. Повторите сеанс для проверки блоков"));}
    drop(f);
    publish(&part,&target)?;
    let _=std::fs::remove_file(dir.join(format!(".perforator-{id}.name")));
    finish_verified(tx,h.size,offset,started,report).await?;
    Ok(target)
}
async fn finish_verified(tx:&mut quinn::SendStream,size:u64,offset:u64,started:Instant,report:&Reporter)->Result<()>{
    // Repeat final byte count for already-completed recovery and zero-size files.
    progress_ack(tx,size).await?;
    write_data(tx,&[3]).await?;
    tx.finish()?;
    // If ACK delivery itself fails, the next connection can verify the already
    // published file instead of overwriting it or downloading it again.
    let stopped=timeout(Duration::from_secs(20),tx.stopped()).await.context("Ожидание доставки финального подтверждения")??;
    ensure!(stopped.is_none(),"Получатель не доставил финальное подтверждение");
    progress::Meter::complete_from(size,offset,started,report);
    Ok(())
}
#[cfg(test)]
mod tests{
    use super::*;
    #[tokio::test]async fn truncates_bad_or_partial_tail(){
        let dir=tempfile::tempdir().unwrap();let path=dir.path().join("partial");
        let one=vec![7u8;BLOCK];let two=vec![8u8;BLOCK];let tail=vec![9u8;123];
        let mut full=blake3::Hasher::new();full.update(&one);full.update(&two);full.update(&tail);
        let h=Manifest{name:"test".into(),size:(2*BLOCK+123) as u64,hash:*full.finalize().as_bytes(),blocks:3};
        let hashes=vec![*blake3::hash(&one).as_bytes(),*blake3::hash(&two).as_bytes(),*blake3::hash(&tail).as_bytes()];
        let mut f=open_partial(&path).await.unwrap();f.write_all(&one).await.unwrap();f.write_all(&two).await.unwrap();f.write_all(&tail[..20]).await.unwrap();f.flush().await.unwrap();
        assert_eq!(recover_prefix(&mut f,&h,&hashes,&|_|{}).await.unwrap(),(2*BLOCK) as u64);
        f.seek(SeekFrom::Start(BLOCK as u64+5)).await.unwrap();f.write_all(&[0]).await.unwrap();f.flush().await.unwrap();
        assert_eq!(recover_prefix(&mut f,&h,&hashes,&|_|{}).await.unwrap(),BLOCK as u64);
        assert_eq!(f.metadata().await.unwrap().len(),BLOCK as u64);
    }
    #[test]fn publication_does_not_overwrite(){
        let d=tempfile::tempdir().unwrap();let part=d.path().join("part");let target=d.path().join("target");
        std::fs::write(&part,b"new").unwrap();std::fs::write(&target,b"old").unwrap();
        assert!(publish(&part,&target).is_err());assert_eq!(std::fs::read(&part).unwrap(),b"new");assert_eq!(std::fs::read(&target).unwrap(),b"old");
        std::fs::remove_file(&target).unwrap();publish(&part,&target).unwrap();assert_eq!(std::fs::read(&target).unwrap(),b"new");
    }
    #[test]fn valid_offsets(){assert!(offset_valid(0,0));assert!(offset_valid(123,123));assert!(!offset_valid(123,1));assert!(offset_valid(2*BLOCK as u64,BLOCK as u64));}
}
