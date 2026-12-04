package io.perforator.app;
import android.app.Activity;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.content.Intent;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import android.view.View;
import android.view.WindowManager;
import android.widget.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public class MainActivity extends Activity {
    static { System.loadLibrary("perforator_core"); }
    private static native String nativeCreate(int role,int ipv6,int port,String manual,String stun,int router,int predict);
    private static native String nativeRun(String peer,String path,String scheduled);
    private static native String nativeLog();
    private static native String nativeValidateTime(String scheduled);
    private static native void nativeCancel();
    private static native String nativeStatus();
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final Handler handler=new Handler(Looper.getMainLooper());
    private LinearLayout root,advanced; private EditText port,manual,stun,peer,scheduled; private CheckBox ipv6,openRouter,predict; private RadioGroup roles;
    private TextView status,fileLabel; private Button create,save,copy,load,pick,start,cancel,export;
    private String own=""; private File selected,received; private boolean busy=false,transferring=false; private int role=0;
    private static final int PICK_FILE=1, LOAD_CONFIG=2, SAVE_CONFIG=3, EXPORT_FILE=4;
    private int dp(int x){return (int)(x*getResources().getDisplayMetrics().density);}
    private TextView label(String t){TextView v=new TextView(this);v.setText(t);v.setTextSize(15);v.setPadding(0,dp(6),0,dp(4));root.addView(v);return v;}
    private EditText edit(String hint,String initial,boolean multi){EditText e=new EditText(this);e.setHint(hint);e.setText(initial);e.setSingleLine(!multi);if(multi)e.setMinLines(3);root.addView(e);return e;}
    private Button button(String text,Runnable action){Button b=new Button(this);b.setText(text);b.setAllCaps(false);b.setOnClickListener(v->action.run());root.addView(b);return b;}
    @Override public void onCreate(Bundle b){super.onCreate(b);ScrollView scroll=new ScrollView(this);root=new LinearLayout(this);root.setOrientation(LinearLayout.VERTICAL);root.setPadding(dp(20),dp(20),dp(20),dp(24));scroll.addView(root);setContentView(scroll);
        TextView title=label("Перфоратор");title.setTextSize(28);label("Прямая зашифрованная передача · без ретрансляторов");
        roles=new RadioGroup(this);roles.setOrientation(RadioGroup.HORIZONTAL);RadioButton s=new RadioButton(this);s.setText("Отправить");s.setId(View.generateViewId());roles.addView(s);RadioButton r=new RadioButton(this);r.setText("Получить");r.setId(View.generateViewId());roles.addView(r);root.addView(roles);roles.check(s.getId());roles.setOnCheckedChangeListener((g,id)->{role=id==s.getId()?0:1;own="";if(selected!=null){selected.delete();selected.getParentFile().delete();}selected=null;fileLabel.setText(role==0?"Файл не выбран":"Сохранение в папку приложения");refresh();});
        button("Расширенные настройки сети",()->advanced.setVisibility(advanced.getVisibility()==View.VISIBLE?View.GONE:View.VISIBLE));LinearLayout main=root;advanced=new LinearLayout(this);advanced.setOrientation(LinearLayout.VERTICAL);main.addView(advanced);root=advanced;advanced.setVisibility(View.GONE);
        ipv6=new CheckBox(this);ipv6.setText("Только IPv6 (иначе IPv4 + IPv6 автоматически)");root.addView(ipv6);openRouter=new CheckBox(this);openRouter.setText("Разрешить открытие UDP-порта на роутере (PCP / NAT-PMP / UPnP)");root.addView(openRouter);
        label("Локальный UDP-порт (0 = автоматический)");port=edit("Порт","0",false);port.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);
        label("Дополнительные IP:порт через запятую (необязательно)");manual=edit("[IPv6]:порт или IPv4:порт","",false);
        label("STUN: до 3 адресов host:port через запятую. Пусто = без серверов");stun=edit("host:port, host:port","",false);predict=new CheckBox(this);predict.setText("Эксперимент: прогноз портов по STUN");root.addView(predict);root=main;
        create=button("1. Создать приглашение",this::prepare);save=button("Сохранить .pfor",()->document(Intent.ACTION_CREATE_DOCUMENT,SAVE_CONFIG,"connection.pfor"));copy=button("Копировать приглашение",()->{((ClipboardManager)getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Perforator invitation",own));status.setText("Скопировано. Не публикуйте ключ сеанса.");});label("Приглашение содержит секрет. Передавайте только доверенному участнику.");
        load=button("2. Открыть приглашение второго устройства",()->document(Intent.ACTION_OPEN_DOCUMENT,LOAD_CONFIG,null));peer=edit("Или вставьте JSON","",true);
        pick=button("3. Выбрать файл",()->document(Intent.ACTION_OPEN_DOCUMENT,PICK_FILE,null));fileLabel=label("Файл не выбран");label("Время запуска UTC (пусто = сейчас)");scheduled=edit("ГГГГ-ММ-ДД ЧЧ:ММ","",false);start=button("4. Подключиться",this::transfer);cancel=button("Отменить",()->{nativeCancel();status.setText("Отмена…");});export=button("Сохранить полученный файл в выбранную папку",()->{if(received!=null)document(Intent.ACTION_CREATE_DOCUMENT,EXPORT_FILE,received.getName());});status=label("Готово");button("Журнал соединения",()->new android.app.AlertDialog.Builder(this).setTitle("Журнал (может содержать IP и имена файлов)").setMessage(nativeLog()).setPositiveButton("Закрыть",null).setNeutralButton("Копировать",(dialog,which)->((ClipboardManager)getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Perforator log",nativeLog()))).show());
        refresh();handler.post(new Runnable(){public void run(){if(transferring){String v=nativeStatus();if(v!=null&&!v.isEmpty())status.setText(v);}handler.postDelayed(this,transferring?500:1000);}});
    }
    private void refresh(){boolean ready=!busy;for(int i=0;i<roles.getChildCount();i++)roles.getChildAt(i).setEnabled(ready);ipv6.setEnabled(ready&&own.isEmpty());openRouter.setEnabled(ready&&own.isEmpty());predict.setEnabled(ready&&own.isEmpty());scheduled.setEnabled(ready);port.setEnabled(ready&&own.isEmpty());manual.setEnabled(ready&&own.isEmpty());stun.setEnabled(ready&&own.isEmpty());create.setEnabled(ready);save.setEnabled(ready&&!own.isEmpty());copy.setEnabled(ready&&!own.isEmpty());load.setEnabled(ready);peer.setEnabled(ready);pick.setVisibility(role==0?View.VISIBLE:View.GONE);pick.setEnabled(ready);start.setEnabled(ready&&!own.isEmpty()&&(role==1||selected!=null));cancel.setEnabled(transferring);export.setVisibility(received==null?View.GONE:View.VISIBLE);export.setEnabled(ready&&received!=null);if(busy||!own.isEmpty())getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);}
    private void prepare(){int p;try{p=Integer.parseInt(port.getText().toString());if(p<0||p>65535)throw new NumberFormatException();}catch(Exception e){status.setText("Неверный порт");return;}final int rr=role,v6=ipv6.isChecked()?1:0,router=openRouter.isChecked()?1:0,guess=predict.isChecked()?1:0;String m=manual.getText().toString(),st=stun.getText().toString();own="";busy=true;refresh();status.setText("Создание приглашения…");worker.execute(()->{String v=nativeCreate(rr,v6,p,m,st,router,guess);runOnUiThread(()->{busy=false;if(v==null||v.startsWith("ERROR:"))status.setText(v==null?"Ошибка JNI":v);else{own=v;status.setText("Приглашение готово. Не закрывайте приложение.\n"+nativeStatus());}refresh();});});}
    private void transfer(){String when=scheduled.getText().toString();String validation=nativeValidateTime(when);if(validation==null||!validation.isEmpty()){status.setText(validation==null?"Ошибка времени":validation);return;}String p=peer.getText().toString();if(p.trim().isEmpty()){status.setText("Откройте приглашение второго устройства");return;}int rr=role;File dest=rr==0?selected:new File(getExternalFilesDir(null)==null?getFilesDir():getExternalFilesDir(null),"received");if(rr==1&&!dest.isDirectory()&&!dest.mkdirs()){status.setText("Не удалось создать папку");return;}own="";busy=true;transferring=true;refresh();status.setText("Подключение…");worker.execute(()->{String v=nativeRun(p,dest.getAbsolutePath(),when);runOnUiThread(()->{busy=false;transferring=false;if(v==null||v.startsWith("ERROR:"))status.setText(v==null?"Ошибка JNI":v);else{if(rr==1)received=new File(v);else if(selected!=null){selected.delete();selected.getParentFile().delete();selected=null;fileLabel.setText("Файл не выбран");}status.setText("Готово: "+v+(rr==1?"\nНажмите кнопку сохранения, чтобы экспортировать файл.":""));}refresh();});});}
    private void document(String action,int request,String name){Intent i=new Intent(action);i.addCategory(Intent.CATEGORY_OPENABLE);i.setType(request==SAVE_CONFIG?"application/json":"*/*");if(name!=null)i.putExtra(Intent.EXTRA_TITLE,name);try{startActivityForResult(i,request);}catch(Exception e){status.setText(e.toString());}}
    private String displayName(Uri u){try(Cursor c=getContentResolver().query(u,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)){if(c!=null&&c.moveToFirst()){String s=c.getString(0);if(s!=null)return s.replaceAll("[\\\\/\\p{Cntrl}]","_");}}catch(Exception ignored){}return "file";}
    private void copyStream(InputStream in,OutputStream out)throws IOException{if(in==null||out==null)throw new IOException("Не удалось открыть файл");byte[] b=new byte[128*1024];int n;while((n=in.read(b))!=-1)out.write(b,0,n);}
    @Override protected void onActivityResult(int request,int result,Intent data){super.onActivityResult(request,result,data);if(result!=RESULT_OK||data==null||data.getData()==null)return;Uri u=data.getData();String snapshot=own;File f=received;busy=true;refresh();status.setText("Работа с файлом…");worker.execute(()->{try{
        if(request==PICK_FILE){String name=displayName(u);if(name.isEmpty()||name.equals(".")||name.equals(".."))name="file";File dir=Files.createTempDirectory(getCacheDir().toPath(),"outgoing-").toFile();File out=new File(dir,name);try(InputStream in=getContentResolver().openInputStream(u);OutputStream os=new FileOutputStream(out)){copyStream(in,os);}catch(Exception e){out.delete();dir.delete();throw e;}runOnUiThread(()->{if(selected!=null){File old=selected;old.delete();old.getParentFile().delete();}selected=out;fileLabel.setText(out.getName()+" · "+out.length()+" байт");});}
        else if(request==LOAD_CONFIG){try(InputStream in=getContentResolver().openInputStream(u);ByteArrayOutputStream out=new ByteArrayOutputStream()){if(in==null)throw new IOException("Файл не открыт");byte[] buf=new byte[2048];int n;while((n=in.read(buf))!=-1){if(out.size()+n>16384)throw new IOException("Слишком большой файл соединения");out.write(buf,0,n);}String v=new String(out.toByteArray(),StandardCharsets.UTF_8);runOnUiThread(()->peer.setText(v));}}
        else if(request==SAVE_CONFIG){try(OutputStream os=getContentResolver().openOutputStream(u,"wt")){if(os==null)throw new IOException("Файл не открыт");os.write(snapshot.getBytes(StandardCharsets.UTF_8));}}
        else if(request==EXPORT_FILE){try(InputStream in=new FileInputStream(f);OutputStream os=getContentResolver().openOutputStream(u,"wt")){copyStream(in,os);}}
        runOnUiThread(()->{busy=false;status.setText("Готово");refresh();});
    }catch(Exception e){runOnUiThread(()->{busy=false;status.setText("Ошибка: "+e);refresh();});}});}
    @Override protected void onDestroy(){handler.removeCallbacksAndMessages(null);nativeCancel();worker.shutdown();super.onDestroy();}
}
