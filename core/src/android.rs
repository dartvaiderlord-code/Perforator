use super::*;
use jni::{JNIEnv, objects::{JClass,JString}, sys::{jint,jstring}};
use std::sync::Mutex;
static SESSION:Mutex<Option<Session>>=Mutex::new(None);
static CANCEL:Mutex<Option<Arc<AtomicBool>>>=Mutex::new(None);
static STATUS:Mutex<String>=Mutex::new(String::new());
static LOG:Mutex<Vec<String>>=Mutex::new(Vec::new());
static PROGRESS:Mutex<String>=Mutex::new(String::new());
fn record(s:String){if progress::Progress::is_event(&s){if let Some(v)=progress::Progress::parse(&s){*PROGRESS.lock().unwrap()=serde_json::to_string(&v).unwrap_or_default();}return;}if !s.starts_with("Передано:")&&!s.starts_with("Получено:")&&!s.starts_with("Адаптивный режим: лимит"){let mut log=LOG.lock().unwrap();if log.len()>=100{log.remove(0);}log.push(s.clone());}*STATUS.lock().unwrap()=s;}
fn input(env:&mut JNIEnv,s:&JString)->Result<String>{Ok(env.get_string(s)?.into())}
fn output(env:&mut JNIEnv,r:Result<String>)->jstring{let s=match r{Ok(v)=>v,Err(e)=>format!("ERROR: {e:#}")};env.new_string(s).map(|x|x.into_raw()).unwrap_or(std::ptr::null_mut())}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeCreate(mut env:JNIEnv,_:JClass,role:jint,ipv6:jint,port:jint,manual:JString,stun:JString,router:jint,predict:jint,bbr:jint,adaptive:jint)->jstring{
    let r=(||{ensure!((0..=65535).contains(&port),"Неверный порт");ensure!(CANCEL.lock().unwrap().is_none(),"Передача уже идёт");let m=input(&mut env,&manual)?;let s=input(&mut env,&stun)?;let mut session=SESSION.lock().unwrap();*session=None;let mut new=Session::create_with_options(if role==0{Role::Send}else{Role::Receive},ipv6!=0,port as u16,&m,&s,router!=0,predict!=0)?;new.set_bbr(bbr!=0);new.set_adaptive(adaptive!=0);let config=new.configuration()?;LOG.lock().unwrap().clear();PROGRESS.lock().unwrap().clear();record(new.diagnosis().to_owned());*session=Some(new);Ok(config)})();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeRun(mut env:JNIEnv,_:JClass,peer:JString,path:JString,scheduled:JString)->jstring{
    let r=(||{let p=input(&mut env,&peer)?;let path=input(&mut env,&path)?;let when=input(&mut env,&scheduled)?;scheduled_time(&when)?;let mut slot=CANCEL.lock().unwrap();ensure!(slot.is_none(),"Передача уже идёт");let session=SESSION.lock().unwrap().take().context("Сначала создайте приглашение")?;let cancel=Arc::new(AtomicBool::new(false));*slot=Some(cancel.clone());*PROGRESS.lock().unwrap()=String::new();*STATUS.lock().unwrap()="Подключение…".into();drop(slot);let result=session.run_scheduled(&p,Path::new(&path),cancel,&record,&when);*CANCEL.lock().unwrap()=None;if let Err(e)=&result{let mut raw=PROGRESS.lock().unwrap();if let Ok(mut p)=serde_json::from_str::<progress::Progress>(&raw){p.interrupted();*raw=serde_json::to_string(&p).unwrap_or_default();}drop(raw);record(format!("Ошибка: {e:#}"));}Ok(result?.to_string_lossy().into_owned())})();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeCancel(_:JNIEnv,_:JClass){if let Some(c)=CANCEL.lock().unwrap().as_ref(){c.store(true,Ordering::Relaxed);}}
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
