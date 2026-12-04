use super::*;
use jni::{JNIEnv, objects::{JClass,JString}, sys::{jint,jstring}};
use std::sync::Mutex;
static SESSION:Mutex<Option<Session>>=Mutex::new(None);
static CANCEL:Mutex<Option<Arc<AtomicBool>>>=Mutex::new(None);
static STATUS:Mutex<String>=Mutex::new(String::new());
fn input(env:&mut JNIEnv,s:&JString)->Result<String>{Ok(env.get_string(s)?.into())}
fn output(env:&mut JNIEnv,r:Result<String>)->jstring{let s=match r{Ok(v)=>v,Err(e)=>format!("ERROR: {e:#}")};env.new_string(s).map(|x|x.into_raw()).unwrap_or(std::ptr::null_mut())}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeCreate(mut env:JNIEnv,_:JClass,role:jint,ipv6:jint,port:jint,manual:JString,stun:JString,router:jint)->jstring{
    let r=(||{ensure!((0..=65535).contains(&port),"Неверный порт");ensure!(CANCEL.lock().unwrap().is_none(),"Передача уже идёт");let m=input(&mut env,&manual)?;let s=input(&mut env,&stun)?;let mut session=SESSION.lock().unwrap();*session=None;let new=Session::create_with_router(if role==0{Role::Send}else{Role::Receive},ipv6!=0,port as u16,&m,&s,router!=0)?;let config=new.configuration()?;*STATUS.lock().unwrap()=new.diagnosis().to_owned();*session=Some(new);Ok(config)})();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeRun(mut env:JNIEnv,_:JClass,peer:JString,path:JString)->jstring{
    let r=(||{let p=input(&mut env,&peer)?;let path=input(&mut env,&path)?;let mut slot=CANCEL.lock().unwrap();ensure!(slot.is_none(),"Передача уже идёт");let session=SESSION.lock().unwrap().take().context("Сначала создайте приглашение")?;let cancel=Arc::new(AtomicBool::new(false));*slot=Some(cancel.clone());*STATUS.lock().unwrap()="Подключение…".into();drop(slot);let result=session.run(&p,Path::new(&path),cancel,&|s|{*STATUS.lock().unwrap()=s;});*CANCEL.lock().unwrap()=None;Ok(result?.to_string_lossy().into_owned())})();output(&mut env,r)
}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeCancel(_:JNIEnv,_:JClass){if let Some(c)=CANCEL.lock().unwrap().as_ref(){c.store(true,Ordering::Relaxed);}}
#[no_mangle] pub extern "system" fn Java_io_perforator_app_MainActivity_nativeStatus(mut env:JNIEnv,_:JClass)->jstring{let s=STATUS.lock().unwrap().clone();output(&mut env,Ok(s))}
