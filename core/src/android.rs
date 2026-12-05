use super::*;
use jni::{JNIEnv, objects::{JClass,JString}, sys::{jint,jstring}};
use std::sync::Mutex;
static SESSION:Mutex<Option<Session>>=Mutex::new(None);
static CANCEL:Mutex<Option<Arc<AtomicBool>>>=Mutex::new(None);
static CANCEL_REQUESTED:AtomicBool=AtomicBool::new(false);
static PAUSE:Mutex<Option<Arc<AtomicBool>>>=Mutex::new(None);
static FILE_NAME:Mutex<String>=Mutex::new(String::new());
static STATUS:Mutex<String>=Mutex::new(String::new());
static LOG:Mutex<Vec<String>>=Mutex::new(Vec::new());
static PROGRESS:Mutex<String>=Mutex::new(String::new());
fn record(s:String){if let Some(name)=s.strip_prefix("PF_FILE:"){*FILE_NAME.lock().unwrap()=name.into();return;}if progress::Progress::is_event(&s){if let Some(v)=progress::Progress::parse(&s){*PROGRESS.lock().unwrap()=serde_json::to_string(&v).unwrap_or_default();}return;}if !s.starts_with("Передано:")&&!s.starts_with("Получено:")&&!s.starts_with("Адаптивный режим: лимит"){let mut log=LOG.lock().unwrap();if log.len()>=100{log.remove(0);}log.push(s.clone());}*STATUS.lock().unwrap()=s;}
fn input(env:&mut JNIEnv,s:&JString)->Result<String>{Ok(env.get_string(s)?.into())}
fn output(env:&mut JNIEnv,r:Result<String>)->jstring{let s=match r{Ok(v)=>v,Err(e)=>format!("ERROR: {e:#}")};env.new_string(s).map(|x|x.into_raw()).unwrap_or(std::ptr::null_mut())}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeCreate(mut env:JNIEnv,_:JClass,role:jint,ipv6:jint,port:jint,manual:JString,stun:JString,router:jint,predict:jint,mode:jint,limit:JString,megabytes:jint)->jstring{
    let r=(||{ensure!((0..=65535).contains(&port),"Неверный порт");ensure!(CANCEL.lock().unwrap().is_none(),"Передача уже идёт");let m=input(&mut env,&manual)?;let s=input(&mut env,&stun)?;let speed=SpeedSettings::parse(SpeedMode::from_index(mode),&input(&mut env,&limit)?,megabytes!=0)?;let mut session=SESSION.lock().unwrap();*session=None;let mut new=Session::create_with_options(if role==0{Role::Send}else{Role::Receive},ipv6!=0,port as u16,&m,&s,router!=0,predict!=0)?;new.set_speed(speed)?;let config=new.configuration()?;LOG.lock().unwrap().clear();PROGRESS.lock().unwrap().clear();record(new.diagnosis().to_owned());*session=Some(new);Ok(config)})();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeRun(mut env:JNIEnv,_:JClass,peer:JString,path:JString,scheduled:JString,mode:jint,limit:JString,megabytes:jint,fd:jint)->jstring{
    let r=(||{let p=input(&mut env,&peer)?;let path=input(&mut env,&path)?;let when=input(&mut env,&scheduled)?;scheduled_time(&when)?;let speed=SpeedSettings::parse(SpeedMode::from_index(mode),&input(&mut env,&limit)?,megabytes!=0)?;let mut slot=CANCEL.lock().unwrap();ensure!(slot.is_none(),"Передача уже идёт");let mut session=SESSION.lock().unwrap().take().context("Сначала создайте приглашение")?;session.set_speed(speed)?;if session.invite.role==Role::Send{
        use std::os::fd::BorrowedFd;
        ensure!(fd>=0,"Не открыт исходный файл");
        // Java owns the descriptor throughout JNI. Duplicate it.
        let borrowed=unsafe{BorrowedFd::borrow_raw(fd)};
        let file=std::fs::File::from(borrowed.try_clone_to_owned()?);
        ensure!(file.metadata()?.is_file(),"Источник не является обычным файлом");
        session.android_source=Some(file);
    }
    let cancel=Arc::new(AtomicBool::new(CANCEL_REQUESTED.load(Ordering::Acquire)));*slot=Some(cancel.clone());*PROGRESS.lock().unwrap()=String::new();*STATUS.lock().unwrap()="Подключение…".into();drop(slot);let pause=Arc::new(AtomicBool::new(false));*PAUSE.lock().unwrap()=Some(pause.clone());FILE_NAME.lock().unwrap().clear();let result=session.run_controlled(&p,Path::new(&path),cancel,pause,&record,&when);*PAUSE.lock().unwrap()=None;*CANCEL.lock().unwrap()=None;if let Err(e)=&result{let mut raw=PROGRESS.lock().unwrap();if let Ok(mut p)=serde_json::from_str::<progress::Progress>(&raw){p.interrupted();*raw=serde_json::to_string(&p).unwrap_or_default();}drop(raw);record(format!("Ошибка: {e:#}"));}Ok(result?.to_string_lossy().into_owned())})();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeCancel(_:JNIEnv,_:JClass){CANCEL_REQUESTED.store(true,Ordering::Release);if let Some(c)=CANCEL.lock().unwrap().as_ref(){c.store(true,Ordering::Relaxed);}}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeStatus(mut env:JNIEnv,_:JClass)->jstring{let s=STATUS.lock().unwrap().clone();output(&mut env,Ok(s))}

#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeLog(mut env:JNIEnv,_:JClass)->jstring{let s=LOG.lock().unwrap().join("\n");output(&mut env,Ok(s))}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeValidateTime(mut env:JNIEnv,_:JClass,s:JString)->jstring{let r=input(&mut env,&s).and_then(|s|scheduled_time(&s)).map(|_|String::new());output(&mut env,r)}

#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeQr(mut env:JNIEnv,_:JClass,text:JString)->jstring{
    let r=input(&mut env,&text).and_then(|s|qr::png(&s)).map(|v|STANDARD.encode(v));output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeReadQr(mut env:JNIEnv,_:JClass,path:JString,role:jint)->jstring{
    let r=input(&mut env,&path).and_then(|s|qr::decode_file(Path::new(&s),if role==0{Role::Send}else{Role::Receive}));output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeValidateInvite(mut env:JNIEnv,_:JClass,text:JString,role:jint)->jstring{
    let r=input(&mut env,&text).and_then(|s|qr::validate_peer(&s,if role==0{Role::Send}else{Role::Receive}));output(&mut env,r)
}

#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeProgress(mut env:JNIEnv,_:JClass)->jstring{let s=PROGRESS.lock().unwrap().clone();output(&mut env,Ok(s))}

#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeContacts(mut env:JNIEnv,_:JClass,path:JString)->jstring{
    let r=(||{let p=input(&mut env,&path)?;Ok(serde_json::to_string(&contacts::list(Path::new(&p))?)?)})();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeSaveContact(mut env:JNIEnv,_:JClass,path:JString,nick:JString,peer:JString,network:JString,mode:jint,limit:JString,megabytes:jint)->jstring{
    let r=(||{
        ensure!(CANCEL.lock().unwrap().is_none(),"Передача уже идёт");
        let path=input(&mut env,&path)?;let nick=input(&mut env,&nick)?;let peer=input(&mut env,&peer)?;
        let network:contacts::Network=serde_json::from_str(&input(&mut env,&network)?)?;
        let speed=SpeedSettings::parse(SpeedMode::from_index(mode),&input(&mut env,&limit)?,megabytes!=0)?;
        let mut guard=SESSION.lock().unwrap();let s=guard.as_mut().context("Сначала создайте приглашение")?;s.set_speed(speed)?;
        let v=contacts::save(Path::new(&path),s,&peer,&nick,network)?;Ok(serde_json::to_string(&v)?)
    })();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeOpenContact(mut env:JNIEnv,_:JClass,path:JString,id:JString,role:jint,best:jint)->jstring{
    let r=(||{
        ensure!(CANCEL.lock().unwrap().is_none(),"Передача уже идёт");
        let path=input(&mut env,&path)?;let id=input(&mut env,&id)?;let path=Path::new(&path);
        let v=contacts::list(path)?.into_iter().find(|v|v.id==id).context("Контакт не найден")?;
        let speed=if best!=0{v.best.map(|v|v.settings).unwrap_or(v.speed)}else{v.speed};
        let mut session=SESSION.lock().unwrap();*session=None;
        let (s,peer,view)=contacts::restore(path,&id,if role==0{Role::Send}else{Role::Receive},Some(speed))?;
        let own=s.configuration()?;LOG.lock().unwrap().clear();PROGRESS.lock().unwrap().clear();record(s.diagnosis().to_owned());
        *session=Some(s);
        Ok(serde_json::json!({"own":own,"peer":peer,"view":view,"mode":speed.mode.index(),"limit":speed.limit_mbps}).to_string())
    })();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeContactAvatar(mut env:JNIEnv,_:JClass,path:JString,id:JString,image:JString)->jstring{
    let r=(||{let p=input(&mut env,&path)?;let id=input(&mut env,&id)?;let im=input(&mut env,&image)?;contacts::set_avatar(Path::new(&p),&id,if im.is_empty(){None}else{Some(Path::new(&im))})?;Ok(String::new())})();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeDeleteContact(mut env:JNIEnv,_:JClass,path:JString,id:JString)->jstring{
    let r=(||{let p=input(&mut env,&path)?;let id=input(&mut env,&id)?;contacts::remove(Path::new(&p),&id)?;Ok(String::new())})();output(&mut env,r)
}

#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeValidateSpeed(mut env:JNIEnv,_:JClass,mode:jint,limit:JString,unit:jint)->jstring{
    let r=input(&mut env,&limit).and_then(|s|SpeedSettings::parse(SpeedMode::from_index(mode),&s,unit!=0)).map(|_|String::new());output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeDiscard(_:JNIEnv,_:JClass){
    if CANCEL.lock().unwrap().is_none(){*SESSION.lock().unwrap()=None;}
}

#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeArmCancel(_:JNIEnv,_:JClass){if CANCEL.lock().unwrap().is_none(){CANCEL_REQUESTED.store(false,Ordering::Release);PROGRESS.lock().unwrap().clear();FILE_NAME.lock().unwrap().clear();*STATUS.lock().unwrap()="Подключение…".into();}}

#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativePause(_:JNIEnv,_:JClass,value:jint){if let Some(p)=PAUSE.lock().unwrap().as_ref(){p.store(value!=0,Ordering::Release);}}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeFileName(mut env:JNIEnv,_:JClass)->jstring{let s=FILE_NAME.lock().unwrap().clone();output(&mut env,Ok(s))}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeStorage(mut env:JNIEnv,_:JClass,path:JString)->jstring{let r=input(&mut env,&path).and_then(|p|Ok(serde_json::to_string(&storage::list(Path::new(&p))?)?));output(&mut env,r)}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeDeleteStored(mut env:JNIEnv,_:JClass,dir:JString,name:JString)->jstring{let r=(||{let d=input(&mut env,&dir)?;let n=input(&mut env,&name)?;storage::delete(Path::new(&d),&n)?;Ok(String::new())})();output(&mut env,r)}
