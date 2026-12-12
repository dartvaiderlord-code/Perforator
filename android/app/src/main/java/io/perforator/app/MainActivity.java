package io.perforator.app;
import android.app.Activity;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.system.Os;
import android.system.OsConstants;
import android.system.StructStat;
import java.security.MessageDigest;
import android.content.Intent;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.database.Cursor;
import android.net.Uri;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.util.Base64;
import android.Manifest;
import android.content.pm.PackageManager;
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
    private static native String nativeCreate(int role,int ipv6,int port,String manual,String stun,int router,int predict,int mode,String limit,int megabytes);
    private static native String nativeRun(String peer,String path,String scheduled,int mode,String limit,int megabytes,int fd);
    private static native String nativeContacts(String path);
    private static native String nativeValidateSpeed(int mode,String limit,int unit);
    private static native void nativeDiscard();
    private static native String nativeSaveContact(String path,String nick,String peer,String network,int mode,String limit,int megabytes);
    private static native String nativeOpenContact(String path,String id,int role,int best);
    private static native String nativeContactAvatar(String path,String id,String image);
    private static native String nativeDeleteContact(String path,String id);
    private static native String nativeLog();
    private static native String nativeQr(String text);
    private static native String nativeReadQr(String path,int role);
    private static native String nativeValidateInvite(String text,int role);
    private static native String nativeValidateTime(String scheduled);
    private static native void nativeCancel();
    private static native void nativeArmCancel();
    private static native void nativePause(int paused);
    private static native String nativeFileName();
    private static native String nativeStorage(String dir);
    private static native String nativeDeleteStored(String dir,String name);
    private static native String nativeStatus();
    private static native String nativeProgress();
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final Handler handler=new Handler(Looper.getMainLooper());
    private int BG=0xff121315,CARD=0xff1b1d20,RAISED=0xff23272b,BORDER=0xff35393e,TEXT=0xffebedf0,MUTED=0xff9fa8b2; private static final int ACCENT=0xffffae4d; private boolean lightTheme=false; private Button lightButton,darkButton;
    private LinearLayout root,advanced,screen,nav,setupPanel,transferCard,connectionPanel; private android.app.Dialog connectionDialog,networkDialog; private Button connectionButton; private TextView connectionStatus; private boolean restoringSettings=false; private TextView transferTitle,transferFile,transferNick,transferPercent,transferAmount,statSpeed,statEta,statIntegrity; private Button pauseButton,detailsButton; private boolean paused=false,remotePaused=false,pausePending=false,finishedCard=false,verifiedCard=false,hasProgress=false,canPause=false; private final Button[] modeButtons=new Button[3]; private final LinearLayout[] pages=new LinearLayout[4]; private final TextView[] navLabels=new TextView[4]; private final NavGlyph[] navIcons=new NavGlyph[4]; private ScrollView pageScroll; private TextView pageTitle,modePill; private int page=0; private EditText port,manual,stun,peer,scheduled; private CheckBox ipv6,openRouter,predict; private RadioGroup roles; private Spinner speedUnit; private int chosenSpeedMode=0; private PopupWindow speedPopup; private static final String[] SPEED_NAMES={"Стабильный","Автоматический","Максимальная скорость"}; private EditText speedLimit; private Button contactsButton; private String activeContact="",contactNick="",avatarContact="";
    private TextView status,fileLabel,progressLabel; private ProgressBar progressBar; private Button create,save,copy,load,pick,start,cancel,export,showQr,saveQr,scanQr,loadQr;
    private String own=""; private Uri selected; private String selectedName=""; private File received;  private boolean busy=false,transferring=false; private int role=0;
    private static final int PICK_FILE=1, LOAD_CONFIG=2, SAVE_CONFIG=3, EXPORT_FILE=4, SAVE_QR=5, LOAD_QR=6, SCAN_QR=7, PICK_AVATAR=8, CAMERA_PERMISSION=101;
    private int dp(int x){return (int)(x*getResources().getDisplayMetrics().density);}
    private TextView label(String t){TextView v=new TextView(this);v.setText(t);v.setTextColor(TEXT);v.setTextSize(15);v.setPadding(0,dp(6),0,dp(4));root.addView(v);return v;}
    private EditText edit(String hint,String initial,boolean multi){EditText e=new EditText(this);e.setHint(hint);e.setText(initial);e.setTextColor(TEXT);e.setHintTextColor(MUTED);e.setBackground(shape(BG,8,BORDER));e.setPadding(dp(12),dp(10),dp(12),dp(10));e.setSingleLine(!multi);if(multi)e.setMinLines(3);root.addView(e);return e;}
    private Button button(String text,Runnable action){Button b=new Button(this);b.setText(text);b.setAllCaps(false);b.setOnClickListener(v->action.run());styleButton(b,false);LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.setMargins(0,dp(4),0,dp(4));root.addView(b,lp);return b;}
    private static final String[] PAGE_NAMES={"Передача","Контакты","Хранилище","Настройки"};
    private android.graphics.drawable.GradientDrawable shape(int color,int radius,int stroke){
        android.graphics.drawable.GradientDrawable d=new android.graphics.drawable.GradientDrawable();d.setColor(color);d.setCornerRadius(dp(radius));if(stroke!=0)d.setStroke(dp(1),stroke);return d;
    }
    private void styleButton(Button b,boolean primary){
        b.setTag(primary?"primary":"secondary");b.setAllCaps(false);b.setTextColor(primary?0xff171311:TEXT);b.setTextSize(14);b.setMinHeight(dp(44));b.setMinimumHeight(dp(44));
        b.setPadding(dp(12),dp(8),dp(12),dp(8));b.setBackground(new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(0x33ffffff),shape(primary?ACCENT:RAISED,10,primary?0:BORDER),null));
    }
    private LinearLayout column(){LinearLayout v=new LinearLayout(this);v.setOrientation(LinearLayout.VERTICAL);return v;}
    private LinearLayout pageCard(LinearLayout parent){
        LinearLayout card=column();card.setTag("card");card.setBackground(shape(CARD,12,BORDER));card.setPadding(dp(14),dp(12),dp(14),dp(12));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.setMargins(0,0,0,dp(12));parent.addView(card,lp);return card;
    }
    private void navigate(int next){
        if(busy&&(next==1||next==2))return;
        page=next;pageTitle.setText(PAGE_NAMES[next]);
        for(int i=0;i<4;i++){pages[i].setVisibility(i==next?View.VISIBLE:View.GONE);navLabels[i].setTextColor(i==next?ACCENT:MUTED);navIcons[i].invalidate();}
        pageScroll.scrollTo(0,0);
        if(next==1)showContacts();if(next==2)showStorage();
    }
    private class NavGlyph extends View{
        final int type;final android.graphics.Paint paint=new android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG);
        NavGlyph(int type){super(MainActivity.this);this.type=type;}
        @Override protected void onDraw(android.graphics.Canvas c){
            super.onDraw(c);c.save();c.translate(getWidth()/2f,getHeight()/2f);float scale=dp(1);c.scale(scale,scale);
            paint.setColor(page==type?ACCENT:MUTED);paint.setStyle(android.graphics.Paint.Style.STROKE);paint.setStrokeWidth(1.7f);paint.setStrokeCap(android.graphics.Paint.Cap.ROUND);paint.setStrokeJoin(android.graphics.Paint.Join.ROUND);
            if(type==0){c.drawLine(-9,-4,9,-4,paint);c.drawLine(5,-8,9,-4,paint);c.drawLine(5,0,9,-4,paint);c.drawLine(9,4,-9,4,paint);c.drawLine(-5,0,-9,4,paint);c.drawLine(-5,8,-9,4,paint);}
            else if(type==1){c.drawCircle(-3,-4,3.5f,paint);c.drawCircle(5,-3,2.7f,paint);c.drawRoundRect(-9,2,3,9,3,3,paint);c.drawLine(6,3,9,8,paint);}
            else if(type==2){c.drawRoundRect(-9,-8,9,8,3,3,paint);c.drawLine(-9,0,9,0,paint);c.drawLine(-5,4,0,4,paint);}
            else{c.drawCircle(0,0,6,paint);c.drawCircle(0,0,2.4f,paint);for(int i=0;i<8;i++){double a=i*Math.PI/4;float x=(float)Math.cos(a),y=(float)Math.sin(a);c.drawLine(6*x,6*y,9*x,9*y,paint);}}
            c.restore();
        }
    }
    @Override public void onCreate(Bundle b){
        lightTheme=getSharedPreferences("ui",MODE_PRIVATE).getBoolean("light",false);setTheme(lightTheme?R.style.PerforatorLightTheme:R.style.PerforatorTheme);setPalette();super.onCreate(b);getWindow().setStatusBarColor(BG);getWindow().setNavigationBarColor(BG);
        screen=column();screen.setTag("screen");screen.setBackgroundColor(BG);setContentView(screen);
        LinearLayout header=new LinearLayout(this);header.setGravity(android.view.Gravity.CENTER_VERTICAL);header.setPadding(dp(16),dp(12),dp(16),dp(10));
        ImageView icon=new ImageView(this);icon.setImageResource(R.drawable.perforator);header.addView(icon,new LinearLayout.LayoutParams(dp(34),dp(34)));
        TextView brand=new TextView(this);brand.setText("Перфоратор");brand.setTextColor(TEXT);brand.setTextSize(18);brand.setTypeface(null,android.graphics.Typeface.BOLD);brand.setPadding(dp(8),0,dp(6),0);brand.setSingleLine(true);brand.setEllipsize(android.text.TextUtils.TruncateAt.END);brand.setAutoSizeTextTypeUniformWithConfiguration(12,18,1,android.util.TypedValue.COMPLEX_UNIT_SP);header.addView(brand,new LinearLayout.LayoutParams(0,dp(36),1f));
        modePill=new TextView(this);modePill.setTextSize(12);modePill.setTag("pill");modePill.setSingleLine(true);modePill.setGravity(android.view.Gravity.CENTER);modePill.setMinHeight(dp(40));modePill.setPadding(dp(10),0,dp(10),0);modePill.setFocusable(true);modePill.setOnClickListener(v->showSpeedPopup());header.addView(modePill,new LinearLayout.LayoutParams(-2,-2));updateModePill();screen.addView(header);
        pageTitle=new TextView(this);pageTitle.setText("Передача");pageTitle.setTextColor(TEXT);pageTitle.setTextSize(25);pageTitle.setTypeface(null,android.graphics.Typeface.BOLD);pageTitle.setPadding(dp(16),dp(8),dp(16),dp(10));screen.addView(pageTitle);
        pageScroll=new ScrollView(this);pageScroll.setFillViewport(true);LinearLayout holder=column();holder.setPadding(dp(16),dp(6),dp(16),dp(12));pageScroll.addView(holder);screen.addView(pageScroll,new LinearLayout.LayoutParams(-1,0,1f));
        for(int i=0;i<4;i++){pages[i]=column();holder.addView(pages[i],new LinearLayout.LayoutParams(-1,-2));pages[i].setVisibility(i==0?View.VISIBLE:View.GONE);}
        setupPanel=column();pages[0].addView(setupPanel);root=pageCard(setupPanel);
        roles=new RadioGroup(this);roles.setOrientation(RadioGroup.HORIZONTAL);RadioButton s=new RadioButton(this);s.setText("Отправить");s.setId(View.generateViewId());roles.addView(s);RadioButton r=new RadioButton(this);r.setText("Получить");r.setId(View.generateViewId());roles.addView(r);root.addView(roles);roles.check(s.getId());roles.setOnCheckedChangeListener((g,id)->{role=id==s.getId()?0:1;nativeDiscard();own="";activeContact="";contactNick="";peer.setText("");selected=null;selectedName="";fileLabel.setText(role==0?"Файл не выбран":"Сохранение в папку приложения");refresh();});
        contactsButton=button("Выбрать контакт",()->navigate(1));
        root=pageCard(pages[3]);label("Скорость передачи");
        for(int i=0;i<3;i++){final int idx=i;modeButtons[i]=button(SPEED_NAMES[i],()->selectSpeedMode(idx));}
        label("Ограничение скорости");speedLimit=edit("0","",false);speedLimit.setInputType(android.text.InputType.TYPE_CLASS_NUMBER|android.text.InputType.TYPE_NUMBER_FLAG_DECIMAL);
        speedUnit=new Spinner(this);speedUnit.setAdapter(new ArrayAdapter<String>(this,android.R.layout.simple_spinner_dropdown_item,new String[]{"Мбит/с","МБ/с"}));root.addView(speedUnit);
        root=pageCard(pages[3]);label("Оформление");
        LinearLayout themes=new LinearLayout(this);
        LinearLayout.LayoutParams themeRow=new LinearLayout.LayoutParams(-1,-2);themeRow.setMargins(0,dp(6),0,dp(10));root.addView(themes,themeRow);
        lightButton=new Button(this);lightButton.setText("Светлая");styleButton(lightButton,false);lightButton.setOnClickListener(v->changeTheme(true));
        LinearLayout.LayoutParams leftTheme=new LinearLayout.LayoutParams(0,-2,1f);leftTheme.setMarginEnd(dp(5));themes.addView(lightButton,leftTheme);
        darkButton=new Button(this);darkButton.setText("Тёмная");styleButton(darkButton,false);darkButton.setOnClickListener(v->changeTheme(false));
        LinearLayout.LayoutParams rightTheme=new LinearLayout.LayoutParams(0,-2,1f);rightTheme.setMarginStart(dp(5));themes.addView(darkButton,rightTheme);updateThemeButtons();
        Button networkButton=button("Расширенные настройки сети",this::showNetwork);settingsSpacing(networkButton);
        LinearLayout main=root;advanced=column();advanced.setPadding(0,0,0,dp(4));root=advanced;
        ipv6=new CheckBox(this);ipv6.setText("Только IPv6");root.addView(ipv6);openRouter=new CheckBox(this);openRouter.setText("Разрешить открытие порта на роутере");root.addView(openRouter);
        label("UDP-порт");port=edit("Порт","0",false);port.setInputType(android.text.InputType.TYPE_CLASS_NUMBER);
        label("Дополнительные IP:порт");manual=edit("[IPv6]:порт или IPv4:порт","",false);
        label("STUN-серверы (пусто — автоматически)");stun=edit("По умолчанию: Google, SIPNET, Fitauto","",false);predict=new CheckBox(this);predict.setText("Прогноз портов по STUN");root.addView(predict);root=main;
        Button logButton=button("Диагностика и журнал",this::showLog);settingsSpacing(logButton);
        root=pageCard(setupPanel);connectionButton=button("Новое подключение",this::showConnection);
        LinearLayout form=root;connectionPanel=column();connectionPanel.setPadding(0,0,0,dp(4));root=connectionPanel;connectionStatus=label("Создайте своё приглашение");
        label("Моё приглашение");connectionStatus.setTextColor(MUTED);
        create=button("Создать приглашение",this::prepare);showQr=button("Показать QR",this::displayQr);saveQr=button("Сохранить QR (PNG)",()->document(Intent.ACTION_CREATE_DOCUMENT,SAVE_QR,"connection-qr.png"));save=button("Сохранить .pfor",()->document(Intent.ACTION_CREATE_DOCUMENT,SAVE_CONFIG,"connection.pfor"));copy=button("Копировать приглашение",()->{((ClipboardManager)getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Perforator invitation",own));status.setText("Скопировано. Не публикуйте ключ сеанса.");});label("Приглашение содержит секрет. Передавайте только доверенному участнику.");
        label("Приглашение абонента");
        scanQr=button("Сканировать QR камерой",this::scanQr);loadQr=button("Прочитать QR с картинки",()->document(Intent.ACTION_OPEN_DOCUMENT,LOAD_QR,null));load=button("Открыть приглашение .pfor",()->document(Intent.ACTION_OPEN_DOCUMENT,LOAD_CONFIG,null));peer=edit("Вставьте приглашение или откройте QR / .pfor","",true);peer.addTextChangedListener(new android.text.TextWatcher(){public void beforeTextChanged(CharSequence s,int a,int c,int f){}public void onTextChanged(CharSequence s,int a,int b,int c){}public void afterTextChanged(android.text.Editable s){if(start!=null)refresh();}});root=form;
        pick=button("Выбрать файл",()->document(Intent.ACTION_OPEN_DOCUMENT,PICK_FILE,null));fileLabel=label("Файл не выбран");scheduled=edit("ГГГГ-ММ-ДД ЧЧ:ММ","",false);scheduled.setVisibility(View.GONE);Button schedule=button("Запланировать передачу (UTC)",()->scheduled.setVisibility(scheduled.getVisibility()==View.VISIBLE?View.GONE:View.VISIBLE));start=button("Подключиться",this::transfer);styleButton(start,true);export=button("Сохранить полученный файл в выбранную папку",()->{if(received!=null)document(Intent.ACTION_CREATE_DOCUMENT,EXPORT_FILE,received.getName());});
        LinearLayout content=root;
        transferCard=pageCard(pages[0]);root=transferCard;
        transferTitle=label("Передача файла");transferTitle.setTextSize(23);transferTitle.setTypeface(null,android.graphics.Typeface.BOLD);
        LinearLayout identity=new LinearLayout(this);identity.setGravity(android.view.Gravity.CENTER_VERTICAL);
        ImageView avatar=new ImageView(this);avatar.setImageResource(R.drawable.perforator);identity.addView(avatar,new LinearLayout.LayoutParams(dp(46),dp(46)));
        LinearLayout names=column();names.setPadding(dp(10),0,0,0);identity.addView(names,new LinearLayout.LayoutParams(0,-2,1f));
        transferNick=new TextView(this);transferNick.setTextColor(TEXT);transferNick.setTypeface(null,android.graphics.Typeface.BOLD);names.addView(transferNick);
        transferFile=new TextView(this);transferFile.setTextColor(MUTED);names.addView(transferFile);root.addView(identity);
        transferPercent=label("0%");transferPercent.setTextSize(30);transferPercent.setTypeface(null,android.graphics.Typeface.BOLD);
        transferAmount=label("");transferAmount.setTextColor(MUTED);
        progressBar=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);progressBar.setMax(1000);progressBar.setProgressTintList(android.content.res.ColorStateList.valueOf(ACCENT));root.addView(progressBar,new LinearLayout.LayoutParams(-1,dp(12)));
        LinearLayout stats=new LinearLayout(this);stats.setPadding(0,dp(12),0,dp(6));root.addView(stats);
        statSpeed=stat(stats,"МБ/с");statEta=stat(stats,"Осталось");statIntegrity=stat(stats,"Целостность");statIntegrity.setText("BLAKE3");
        progressLabel=new TextView(this);progressLabel.setVisibility(View.GONE);
        LinearLayout actions=new LinearLayout(this);root.addView(actions);LinearLayout cardRoot=root;root=column();pauseButton=button("Пауза",this::togglePause);styleButton(pauseButton,true);actions.addView(root,new LinearLayout.LayoutParams(0,-2,1f));root=column();cancel=button("Отмена",this::cancelCard);actions.addView(root,new LinearLayout.LayoutParams(0,-2,1f));root=cardRoot;
        detailsButton=button("Подробнее",()->brandedDialog("Подробнее",progressLabel.getText()+"\n\n"+nativeLog(),null,null,null,"Закрыть",null));
        root=content;
        LinearLayout footer=column();footer.setTag("flat-card");footer.setBackgroundColor(CARD);footer.setPadding(dp(16),dp(4),dp(16),dp(4));screen.addView(footer);root=footer;
        status=label("Готово");status.setMaxLines(2);status.setTextColor(MUTED);root=content;
        nav=new LinearLayout(this);nav.setTag("flat-card");nav.setBackgroundColor(CARD);nav.setPadding(dp(4),dp(6),dp(4),dp(6));
        for(int i=0;i<4;i++){final int index=i;LinearLayout item=column();item.setGravity(android.view.Gravity.CENTER);NavGlyph glyph=new NavGlyph(i);navIcons[i]=glyph;item.addView(glyph,new LinearLayout.LayoutParams(dp(26),dp(26)));TextView text=new TextView(this);navLabels[i]=text;text.setText(PAGE_NAMES[i]);text.setTextSize(11);text.setGravity(android.view.Gravity.CENTER);text.setTextColor(i==0?ACCENT:MUTED);item.addView(text,new LinearLayout.LayoutParams(-1,-2));item.setMinimumHeight(dp(54));item.setContentDescription(PAGE_NAMES[i]);item.setOnClickListener(v->navigate(index));nav.addView(item,new LinearLayout.LayoutParams(0,-2,1f));}screen.addView(nav);
        restoreSpeed();refresh();worker.execute(this::cleanLegacyCache);handler.post(new Runnable(){public void run(){if(transferring){String v=nativeStatus();if(v!=null&&!v.isEmpty()){status.setText(v);if(v.equals("Передача приостановлена"))pausePending=false;if(v.equals("Пауза у абонента"))remotePaused=true;if(v.startsWith("Прямой защищённый канал")||v.startsWith("Возобновление передачи"))remotePaused=false;}updateProgress();updateCard();}handler.postDelayed(this,transferring?500:1000);}});
    }
    private void refresh(){boolean ready=!busy;updateCard();updateModes();if(connectionStatus!=null)connectionStatus.setText(!own.isEmpty()?"Своё приглашение готово":busy?"Создание приглашения…":"Создайте своё приглашение");if(connectionButton!=null){connectionButton.setEnabled(ready);connectionButton.setText(!own.isEmpty()&&!peer.getText().toString().trim().isEmpty()?"Приглашения готовы":"Новое подключение");}if(lightButton!=null)lightButton.setEnabled(ready);if(darkButton!=null)darkButton.setEnabled(ready);if(busy&&(page==1||page==2)){page=0;pageTitle.setText(PAGE_NAMES[0]);for(int i=0;i<4;i++){pages[i].setVisibility(i==0?View.VISIBLE:View.GONE);if(navLabels[i]!=null){navLabels[i].setTextColor(i==0?ACCENT:MUTED);navIcons[i].invalidate();}}}for(int i=0;i<roles.getChildCount();i++)roles.getChildAt(i).setEnabled(ready);ipv6.setEnabled(ready&&own.isEmpty());openRouter.setEnabled(ready&&own.isEmpty());predict.setEnabled(ready&&own.isEmpty());modePill.setEnabled(ready);if(!ready&&speedPopup!=null)speedPopup.dismiss();for(Button b:modeButtons)if(b!=null)b.setEnabled(ready);speedUnit.setEnabled(ready);speedLimit.setEnabled(ready);contactsButton.setEnabled(ready);scheduled.setEnabled(ready);port.setEnabled(ready&&own.isEmpty());manual.setEnabled(ready&&own.isEmpty());stun.setEnabled(ready&&own.isEmpty());create.setEnabled(ready);showQr.setEnabled(ready&&!own.isEmpty());saveQr.setEnabled(ready&&!own.isEmpty());scanQr.setEnabled(ready);loadQr.setEnabled(ready);save.setEnabled(ready&&!own.isEmpty());copy.setEnabled(ready&&!own.isEmpty());load.setEnabled(ready);peer.setEnabled(ready);pick.setVisibility(role==0?View.VISIBLE:View.GONE);pick.setEnabled(ready);start.setEnabled(ready&&!own.isEmpty()&&!peer.getText().toString().trim().isEmpty()&&(role==1||selected!=null));export.setVisibility(received==null?View.GONE:View.VISIBLE);export.setEnabled(ready&&received!=null);if(busy||!own.isEmpty())getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);}
    private void prepare(){if(!validSpeed())return;int p;try{p=Integer.parseInt(port.getText().toString());if(p<0||p>65535)throw new NumberFormatException();}catch(Exception e){status.setText("Неверный порт");return;}final int rr=role,v6=ipv6.isChecked()?1:0,router=openRouter.isChecked()?1:0,guess=predict.isChecked()?1:0,mode=chosenSpeedMode,unit=speedUnit.getSelectedItemPosition();final String limit=speedLimit.getText().toString();String m=manual.getText().toString(),st=stun.getText().toString();own="";activeContact="";contactNick="";hideProgress();busy=true;refresh();status.setText("Создание приглашения…");worker.execute(()->{String v=nativeCreate(rr,v6,p,m,st,router,guess,mode,limit,unit);runOnUiThread(()->{busy=false;if(v==null||v.startsWith("ERROR:")){status.setText(v==null?"Ошибка JNI":v);}else{own=v;status.setText("Приглашение готово. Не закрывайте приложение.\n"+nativeStatus());}refresh();if(v==null||v.startsWith("ERROR:"))connectionStatus.setText(v==null?"Ошибка JNI":v);});});}
    private void transfer(){if(!validSpeed())return;String when=scheduled.getText().toString();String validation=nativeValidateTime(when);if(validation==null||!validation.isEmpty()){status.setText(validation==null?"Ошибка времени":validation);return;}String p=peer.getText().toString();if(p.trim().isEmpty()){status.setText("Откройте приглашение второго устройства");showConnection();return;}int rr=role;final int mode=chosenSpeedMode,unit=speedUnit.getSelectedItemPosition();final String limit=speedLimit.getText().toString();final Uri sourceUri=selected;final String sourceName=selectedName;File dest=receivedDir();if(rr==1&&!dest.isDirectory()&&!dest.mkdirs()){status.setText("Не удалось создать папку");return;}own="";hideProgress();paused=false;remotePaused=false;pausePending=false;finishedCard=false;verifiedCard=false;hasProgress=false;canPause=false;transferNick.setText(contactNick.isEmpty()?"Абонент":contactNick);transferFile.setText(sourceName.isEmpty()?"Получение файла":sourceName);busy=true;transferring=true;nativeArmCancel();refresh();status.setText("Подключение…");worker.execute(()->{
        String result;
        try{
            if(rr==0){
                try(ParcelFileDescriptor fd=getContentResolver().openFileDescriptor(sourceUri,"r")){
                    checkSource(fd);
                    result=nativeRun(p,sourceName,when,mode,limit,unit,fd.getFd());
                }
            }else result=nativeRun(p,dest.getAbsolutePath(),when,mode,limit,unit,-1);
        }catch(Exception e){result="ERROR: "+e.getMessage();}
        final String v=result;runOnUiThread(()->{busy=false;transferring=false;paused=false;remotePaused=false;pausePending=false;finishedCard=true;updateProgress();if(v==null||v.startsWith("ERROR:"))status.setText(v==null?"Ошибка JNI":v);else{if(rr==1)received=new File(v);else if(selected!=null){selected=null;selectedName="";fileLabel.setText("Файл не выбран");}status.setText("Готово: "+v+(rr==1?"\nНажмите кнопку сохранения, чтобы экспортировать файл.":""));}refresh();});});}
    private long checkSource(ParcelFileDescriptor fd)throws Exception{
        if(fd==null)throw new IOException("Не удалось открыть источник");
        StructStat st=Os.fstat(fd.getFileDescriptor());
        if(!OsConstants.S_ISREG(st.st_mode)||st.st_size<0)throw new IOException("Источник не поддерживает прямое чтение. Сначала сохраните файл локально через файловый менеджер.");
        try{Os.lseek(fd.getFileDescriptor(),0,OsConstants.SEEK_SET);}
        catch(Exception e){throw new IOException("Источник не поддерживает перемотку для докачки. Сначала сохраните его локально.",e);}
        return st.st_size;
    }
    private File receivedDir(){File base=getExternalFilesDir(null);return new File(base==null?getFilesDir():base,"received");}
    private void cleanLegacyCache(){
        File[] dirs=getCacheDir().listFiles();if(dirs==null)return;
        for(File d:dirs){
            if(!d.getName().startsWith("outgoing-")||Files.isSymbolicLink(d.toPath())||!d.isDirectory())continue;
            File[] files=d.listFiles();if(files==null)continue;
            for(File f:files)if(Files.isSymbolicLink(f.toPath())||f.isFile())f.delete();
            d.delete();
        }
    }
    private void exportVerified(File source,Uri uri)throws Exception{
        long size=source.length();
        MessageDigest expected=MessageDigest.getInstance("SHA-256");
        try(ParcelFileDescriptor pfd=getContentResolver().openFileDescriptor(uri,"rw")){
            if(pfd==null)throw new IOException("Не удалось открыть назначение");
            StructStat src=Os.stat(source.getAbsolutePath()),dst=Os.fstat(pfd.getFileDescriptor());
            if(src.st_dev==dst.st_dev&&src.st_ino==dst.st_ino)throw new IOException("Нельзя экспортировать файл в него самого");
            if(!OsConstants.S_ISREG(dst.st_mode))throw new IOException("Назначение не поддерживает проверяемую запись");
            Os.ftruncate(pfd.getFileDescriptor(),0);Os.lseek(pfd.getFileDescriptor(),0,OsConstants.SEEK_SET);
            try(InputStream in=new FileInputStream(source);FileOutputStream out=new ParcelFileDescriptor.AutoCloseOutputStream(pfd.dup())){
                byte[] buf=new byte[256*1024];long copied=0;int n;
                while((n=in.read(buf))!=-1){out.write(buf,0,n);expected.update(buf,0,n);copied+=n;}
                out.flush();out.getFD().sync();
                if(copied!=size||source.length()!=size)throw new IOException("Размер исходника изменился");
            }
        }
        MessageDigest actual=MessageDigest.getInstance("SHA-256");long read=0;
        try(InputStream in=getContentResolver().openInputStream(uri)){
            if(in==null)throw new IOException("Не удалось повторно прочитать экспортированный файл");
            byte[] buf=new byte[256*1024];int n;while((n=in.read(buf))!=-1){actual.update(buf,0,n);read+=n;}
        }
        if(read!=size||!MessageDigest.isEqual(expected.digest(),actual.digest()))throw new IOException("Экспорт не прошёл проверку SHA-256; внутренняя копия сохранена");
        if(!source.delete())throw new IOException("Экспорт проверен, но внутренняя копия не удалена");
    }
    private void showLog(){brandedDialog("Диагностика и журнал",nativeLog(),null,"Копировать",d->{((ClipboardManager)getSystemService(CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("Perforator log",nativeLog()));}, "Закрыть",null);}
    private void showStorage(){
        pages[2].removeAllViews();LinearLayout panel=pageCard(pages[2]);
        String raw=nativeStorage(receivedDir().getAbsolutePath());if(failed(raw)){status.setText(raw==null?"Ошибка хранилища":raw);return;}
        try{
            org.json.JSONArray rows=new org.json.JSONArray(raw);
            if(rows.length()==0){TextView empty=new TextView(this);empty.setText("Нет файлов");panel.addView(empty);}
            for(int i=0;i<rows.length();i++){
                org.json.JSONObject v=rows.getJSONObject(i);String name=v.getString("name"),title=v.getString("title");boolean partial=v.getBoolean("partial");
                File f=new File(receivedDir(),name);
                LinearLayout row=column();row.setPadding(0,dp(7),0,dp(7));panel.addView(row);
                TextView label=new TextView(this);label.setText(title);label.setTextColor(TEXT);label.setTypeface(null,android.graphics.Typeface.BOLD);row.addView(label);
                TextView meta=new TextView(this);meta.setText(formatSize(v.getLong("bytes"))+" · "+(partial?"Незавершённый":"Получен"));meta.setTextColor(MUTED);row.addView(meta);
                LinearLayout actions=new LinearLayout(this);row.addView(actions);
                Button use=new Button(this);use.setText(partial?"Продолжить":"Открыть");styleButton(use,false);actions.addView(use,new LinearLayout.LayoutParams(0,-2,1f));
                use.setOnClickListener(x->{if(partial){finishedCard=false;hideProgress();navigate(0);if(role!=1)roles.check(roles.getChildAt(1).getId());status.setText("Выберите контакт для докачки");refresh();}else{received=f;document(Intent.ACTION_CREATE_DOCUMENT,EXPORT_FILE,f.getName());}});
                Button del=new Button(this);del.setText("Удалить");styleButton(del,false);actions.addView(del,new LinearLayout.LayoutParams(0,-2,1f));
                del.setOnClickListener(x->confirm("Удалить файл?",title,"Удалить",()->{
                    String result=nativeDeleteStored(receivedDir().getAbsolutePath(),name);if(!failed(result)&&f.equals(received))received=null;status.setText(failed(result)?result:"Файл удалён");showStorage();refresh();
                }));
            }
        }catch(Exception ex){status.setText("Ошибка хранилища: "+ex.getMessage());}
    }
    private boolean validSpeed(){String v=nativeValidateSpeed(chosenSpeedMode,speedLimit.getText().toString(),speedUnit.getSelectedItemPosition());if(v==null||!v.isEmpty()){status.setText(v==null?"Ошибка лимита":v);return false;}return true;}
    private String bookPath(){return new File(new File(getFilesDir(),"contacts"),"contacts.json").getAbsolutePath();}
    private boolean failed(String v){return v==null||v.startsWith("ERROR:");}
    private String speedName(org.json.JSONObject sample){
        org.json.JSONObject settings=sample.optJSONObject("settings");String mode=settings==null?"":settings.optString("mode");
        return mode.equals("fast")?"Максимальная скорость":mode.equals("auto")?"Автоматический":"Стабильный";
    }
    private void showContacts(){
        String raw=nativeContacts(bookPath());if(failed(raw)){status.setText(raw==null?"Ошибка контактов":raw);return;}
        try{
            org.json.JSONArray rows=new org.json.JSONArray(raw);
            pages[1].removeAllViews();LinearLayout list=pageCard(pages[1]);
            TextView direction=new TextView(this);direction.setText(role==0?"Отправка":"Получение");list.addView(direction);
            Button add=new Button(this);add.setText("+ Добавить");styleButton(add,true);add.setOnClickListener(v->{if(!own.isEmpty()&&!peer.getText().toString().trim().isEmpty())askNick();else{navigate(0);showConnection();status.setText("Создайте и обменяйте приглашения");}});list.addView(add);
            if(rows.length()==0){TextView empty=new TextView(this);empty.setText("Контактов пока нет");list.addView(empty);}
            for(int i=0;i<rows.length();i++){
                org.json.JSONObject c=rows.getJSONObject(i);String id=c.getString("id"),nick=c.getString("nick");
                LinearLayout row=new LinearLayout(this);row.setPadding(0,dp(10),0,dp(10));row.setOrientation(LinearLayout.HORIZONTAL);list.addView(row);
                ImageView image=new ImageView(this);image.setImageResource(R.drawable.perforator);image.setScaleType(ImageView.ScaleType.CENTER_CROP);
                if(!c.isNull("avatar"))try{byte[] b=Base64.decode(c.getString("avatar"),Base64.DEFAULT);Bitmap bitmap=BitmapFactory.decodeByteArray(b,0,b.length);if(bitmap!=null)image.setImageBitmap(bitmap);}catch(Exception ignored){}
                row.addView(image,new LinearLayout.LayoutParams(dp(46),dp(46)));
                LinearLayout info=new LinearLayout(this);info.setOrientation(LinearLayout.VERTICAL);row.addView(info,new LinearLayout.LayoutParams(0,-2,1f));
                TextView name=new TextView(this);name.setText(nick);name.setTextSize(15);name.setTextColor(TEXT);info.addView(name);
                org.json.JSONObject last=c.optJSONObject("last"),best=c.optJSONObject("best");
                {TextView t=new TextView(this);t.setText(last!=null?String.format(java.util.Locale.getDefault(),"Последняя скорость: %.2f МБ/с",last.optDouble("mb_per_sec")):"Нет передач");t.setTextColor(MUTED);t.setTextSize(12);info.addView(t);}
                
                Button use=new Button(this);use.setText("Передача");styleButton(use,false);use.setOnClickListener(v->{navigate(0);openContact(id,false);});row.addView(use,new LinearLayout.LayoutParams(-2,-2));
                Button more=new Button(this);more.setText("…");styleButton(more,false);row.addView(more,new LinearLayout.LayoutParams(dp(46),-2));
                more.setOnClickListener(v->{
                    PopupMenu menu=new PopupMenu(this,more);
                    if(best!=null)menu.getMenu().add(0,1,0,"Лучшие параметры");
                    menu.getMenu().add(0,2,0,"Аватар");if(!c.isNull("avatar"))menu.getMenu().add(0,3,0,"Сбросить аватар");menu.getMenu().add(0,4,0,"Удалить");
                    menu.setOnMenuItemClickListener(item->{
                        switch(item.getItemId()){
                            case 1:navigate(0);openContact(id,true);break;
                            case 2:avatarContact=id;document(Intent.ACTION_OPEN_DOCUMENT,PICK_AVATAR,null);break;
                            case 3:String res=nativeContactAvatar(bookPath(),id,"");status.setText(failed(res)?res:"Аватар сброшен");showContacts();break;
                            case 4:confirm("Удалить "+nick+"?","Будут удалены локальные ключи профиля.","Удалить",()->{String res2=nativeDeleteContact(bookPath(),id);if(!failed(res2)&&id.equals(activeContact)){nativeDiscard();activeContact="";contactNick="";own="";peer.setText("");refresh();}status.setText(failed(res2)?res2:"Контакт удалён");showContacts();});break;
                        }return true;
                    });menu.show();
                });
            }
        }catch(Exception e){status.setText("Контакты: "+e.getMessage());}
    }
    private void askNick(){
        EditText name=new EditText(this);name.setHint("Имя контакта, например Братишка");name.setText(contactNick);name.setSingleLine(true);name.setTextColor(TEXT);name.setHintTextColor(MUTED);name.setBackground(shape(BG,8,BORDER));name.setPadding(dp(12),dp(10),dp(12),dp(10));brandedDialog("Сохранить контакт","Второй участник также должен сохранить свои приглашения.",name,"Отмена",null,"Сохранить",d->{if(name.getText().toString().trim().isEmpty()){name.setError("Введите ник");return;}d.dismiss();saveContact(name.getText().toString());});
    }
    private void saveContact(String nick){
        try{
            org.json.JSONObject n=new org.json.JSONObject();n.put("ipv6",ipv6.isChecked());n.put("manual",manual.getText().toString());n.put("stun",stun.getText().toString());n.put("router",openRouter.isChecked());n.put("predict",predict.isChecked());
            String raw=nativeSaveContact(bookPath(),nick,peer.getText().toString(),n.toString(),chosenSpeedMode,speedLimit.getText().toString(),speedUnit.getSelectedItemPosition());
            if(failed(raw)){status.setText(raw==null?"Ошибка контакта":raw);return;}
            org.json.JSONObject v=new org.json.JSONObject(raw);activeContact=v.getString("id");contactNick=v.getString("nick");status.setText("Контакт сохранён: "+contactNick);if(page==1)showContacts();
        }catch(Exception e){status.setText("Контакты: "+e.getMessage());}
    }
    private void openContact(String id,boolean best){
        own="";peer.setText("");activeContact="";contactNick="";hideProgress();busy=true;refresh();status.setText("Открытие контакта…");final int rr=role;
        worker.execute(()->{String raw=nativeOpenContact(bookPath(),id,rr,best?1:0);runOnUiThread(()->{
            busy=false;
            try{
                if(failed(raw))throw new IOException(raw==null?"Ошибка контакта":raw);
                org.json.JSONObject out=new org.json.JSONObject(raw),v=out.getJSONObject("view"),n=v.getJSONObject("network");
                own=out.getString("own");peer.setText(out.getString("peer"));activeContact=v.getString("id");contactNick=v.getString("nick");
                port.setText(""+v.getInt("port"));ipv6.setChecked(n.getBoolean("ipv6"));manual.setText(n.getString("manual"));stun.setText(n.getString("stun"));openRouter.setChecked(n.getBoolean("router"));predict.setChecked(n.getBoolean("predict"));
                chosenSpeedMode=clampSpeedMode(out.getInt("mode"));speedUnit.setSelection(0);double lim=out.getDouble("limit");speedLimit.setText(lim==0?"":java.math.BigDecimal.valueOf(lim).stripTrailingZeros().toPlainString());updateModes();saveSpeed();
                status.setText("Контакт готов: "+contactNick+". На втором устройстве выберите противоположную роль.");
            }catch(Exception e){status.setText(e.getMessage());}refresh();
        });});
    }
    private TextView stat(LinearLayout row,String caption){
        LinearLayout tile=column();tile.setTag("tile");tile.setBackground(shape(RAISED,8,0));tile.setPadding(dp(8),dp(9),dp(8),dp(9));
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1f);lp.setMargins(dp(3),0,dp(3),0);row.addView(tile,lp);
        TextView value=new TextView(this);value.setTextColor(TEXT);value.setTextSize(16);value.setTypeface(null,android.graphics.Typeface.BOLD);value.setText("—");tile.addView(value);
        TextView text=new TextView(this);text.setTextColor(MUTED);text.setTextSize(11);text.setText(caption);tile.addView(text);return value;
    }
    private void settingsSpacing(Button b){
        LinearLayout.LayoutParams lp=(LinearLayout.LayoutParams)b.getLayoutParams();lp.setMargins(0,dp(6),0,dp(6));b.setLayoutParams(lp);
    }
    private void detach(View v){if(v.getParent() instanceof android.view.ViewGroup)((android.view.ViewGroup)v.getParent()).removeView(v);}
    // All app-owned modal windows use the same palette and controls as the main screen.
    // The system's document picker, permission requests and keyboard remain native.
    private interface DialogAction{void run(android.app.Dialog dialog);}
    private TextView dialogText(String value){
        TextView text=new TextView(this);text.setText(value);text.setTextSize(14);text.setTextColor(MUTED);
        text.setPadding(0,0,0,dp(8));text.setLineSpacing(dp(2),1f);return text;
    }
    private class DialogScroll extends ScrollView{
        DialogScroll(){super(MainActivity.this);setFillViewport(false);setVerticalScrollBarEnabled(true);}
        @Override protected void onMeasure(int widthSpec,int heightSpec){
            int height=getResources().getDisplayMetrics().heightPixels;
            int cap=Math.max(dp(48),Math.min((int)(height*0.62f),height-dp(190)));
            if(View.MeasureSpec.getMode(heightSpec)!=View.MeasureSpec.UNSPECIFIED)cap=Math.min(cap,View.MeasureSpec.getSize(heightSpec));
            super.onMeasure(widthSpec,View.MeasureSpec.makeMeasureSpec(cap,View.MeasureSpec.AT_MOST));
        }
    }
    private android.app.Dialog brandedDialog(String title,String message,View content,String secondary,DialogAction onSecondary,String primary,DialogAction onPrimary){
        final android.app.Dialog dialog=new android.app.Dialog(this,lightTheme?R.style.PerforatorLightDialog:R.style.PerforatorDarkDialog);
        dialog.requestWindowFeature(android.view.Window.FEATURE_NO_TITLE);
        LinearLayout panel=column();panel.setBackground(shape(CARD,16,BORDER));panel.setPadding(dp(18),dp(16),dp(18),dp(16));
        panel.setFocusableInTouchMode(true);
        LinearLayout header=new LinearLayout(this);header.setGravity(android.view.Gravity.CENTER_VERTICAL);
        TextView heading=new TextView(this);heading.setText(title);heading.setTextColor(TEXT);heading.setTextSize(20);heading.setTypeface(null,android.graphics.Typeface.BOLD);
        header.addView(heading,new LinearLayout.LayoutParams(0,-2,1f));
        Button close=new Button(this);close.setText("×");close.setContentDescription("Закрыть");styleButton(close,false);close.setTextSize(20);close.setMinWidth(0);close.setMinimumWidth(0);close.setPadding(0,0,0,0);
        close.setOnClickListener(v->dialog.dismiss());header.addView(close,new LinearLayout.LayoutParams(dp(44),dp(44)));panel.addView(header);
        DialogScroll scroll=new DialogScroll();LinearLayout body=column();
        if(message!=null&&!message.isEmpty())body.addView(dialogText(message));
        if(content!=null){detach(content);body.addView(content,new LinearLayout.LayoutParams(-1,-2));}
        scroll.addView(body,new ScrollView.LayoutParams(-1,-2));LinearLayout.LayoutParams bodyParams=new LinearLayout.LayoutParams(-1,-2,1f);bodyParams.topMargin=dp(12);panel.addView(scroll,bodyParams);
        if(primary!=null||secondary!=null){
            LinearLayout footer=new LinearLayout(this);footer.setGravity(android.view.Gravity.CENTER_VERTICAL);
            LinearLayout.LayoutParams footerParams=new LinearLayout.LayoutParams(-1,-2);footerParams.topMargin=dp(16);panel.addView(footer,footerParams);
            if(secondary!=null){
                Button b=new Button(this);b.setText(secondary);styleButton(b,false);
                LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1f);if(primary!=null)lp.setMarginEnd(dp(8));footer.addView(b,lp);
                b.setOnClickListener(v->{if(onSecondary==null)dialog.dismiss();else onSecondary.run(dialog);});
            }
            if(primary!=null){
                Button b=new Button(this);b.setText(primary);styleButton(b,true);
                footer.addView(b,new LinearLayout.LayoutParams(0,-2,1f));
                b.setOnClickListener(v->{if(onPrimary==null)dialog.dismiss();else onPrimary.run(dialog);});
            }
        }
        dialog.setContentView(panel);dialog.setCanceledOnTouchOutside(false);
        android.view.Window window=dialog.getWindow();
        if(window!=null){
            window.setBackgroundDrawable(new android.graphics.drawable.ColorDrawable(android.graphics.Color.TRANSPARENT));
            window.addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);window.setDimAmount(0.62f);window.setGravity(android.view.Gravity.CENTER);
            window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE|WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
        }
        panel.requestFocus();dialog.show();
        if(window!=null){int width=Math.min(dp(500),getResources().getDisplayMetrics().widthPixels-dp(32));window.setLayout(width,WindowManager.LayoutParams.WRAP_CONTENT);}
        return dialog;
    }
    private void confirm(String title,String message,String primary,Runnable action){
        brandedDialog(title,message,null,"Отмена",null,primary,d->{d.dismiss();action.run();});
    }
    private void showConnection(){
        if(connectionDialog!=null&&connectionDialog.isShowing())return;
        connectionDialog=brandedDialog("Новое подключение","1. Создайте своё приглашение. 2. Обменяйтесь приглашениями. 3. При необходимости сохраните пару как контакт.",connectionPanel,"Сохранить как контакт",d->{
            if(busy)return;
            if(own.isEmpty()||peer.getText().toString().trim().isEmpty()){connectionStatus.setText("Нужны оба приглашения");return;}
            d.dismiss();askNick();
        },"Готово",d->{
            if(busy)return;
            if(own.isEmpty()||peer.getText().toString().trim().isEmpty()){connectionStatus.setText("Нужны оба приглашения");return;}
            d.dismiss();refresh();
        });
    }
    private void showNetwork(){
        if(networkDialog!=null&&networkDialog.isShowing())return;
        recolor(advanced,MUTED);
        networkDialog=brandedDialog("Настройки сети",null,advanced,null,null,"Сохранить",d->{
            try{int n=Integer.parseInt(port.getText().toString());if(n<0||n>65535)throw new NumberFormatException();d.dismiss();}
            catch(NumberFormatException e){port.setError("0–65535");}
        });
    }
    private void restoreSpeed(){
        android.content.SharedPreferences prefs=getSharedPreferences("ui",MODE_PRIVATE);restoringSettings=true;
        chosenSpeedMode=clampSpeedMode(prefs.getInt("speedMode",0));speedLimit.setText(prefs.getString("speedLimit",""));speedUnit.setSelection(prefs.getInt("speedUnit",0)==1?1:0);restoringSettings=false;
        speedLimit.addTextChangedListener(new android.text.TextWatcher(){public void beforeTextChanged(CharSequence s,int a,int c,int f){}public void onTextChanged(CharSequence s,int a,int b,int c){}public void afterTextChanged(android.text.Editable s){saveSpeed();}});
        speedUnit.setOnItemSelectedListener(new android.widget.AdapterView.OnItemSelectedListener(){public void onItemSelected(android.widget.AdapterView<?> p,View v,int i,long id){saveSpeed();}public void onNothingSelected(android.widget.AdapterView<?> p){}});
        updateModes();
    }
    private void saveSpeed(){
        if(restoringSettings||speedLimit==null||speedUnit==null)return;
        String text=speedLimit.getText().toString();
        String validation=nativeValidateSpeed(chosenSpeedMode,text,speedUnit.getSelectedItemPosition());
        android.content.SharedPreferences.Editor prefs=getSharedPreferences("ui",MODE_PRIVATE).edit().putInt("speedMode",chosenSpeedMode);
        if(validation!=null&&validation.isEmpty())prefs.putString("speedLimit",text).putInt("speedUnit",speedUnit.getSelectedItemPosition());prefs.apply();
    }
    private void setPalette(){
        BG=lightTheme?0xfff3f4f6:0xff121315;CARD=lightTheme?0xffffffff:0xff1b1d20;RAISED=lightTheme?0xffe9ecf0:0xff23272b;
        BORDER=lightTheme?0xffd2d6dc:0xff35393e;TEXT=lightTheme?0xff1b1e23:0xffebedf0;MUTED=lightTheme?0xff525b66:0xff9fa8b2;
    }
    private void updateThemeButtons(){
        if(lightButton==null||darkButton==null)return;lightButton.setBackground(shape(RAISED,8,lightTheme?ACCENT:BORDER));darkButton.setBackground(shape(RAISED,8,!lightTheme?ACCENT:BORDER));
    }
    private void changeTheme(boolean value){
        if(busy||value==lightTheme)return;
        int oldMuted=MUTED;lightTheme=value;setPalette();setTheme(value?R.style.PerforatorLightTheme:R.style.PerforatorTheme);
        getSharedPreferences("ui",MODE_PRIVATE).edit().putBoolean("light",value).apply();
        getWindow().setStatusBarColor(BG);getWindow().setNavigationBarColor(BG);
        getWindow().getDecorView().setSystemUiVisibility(value?View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR|View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR:0);
        recolor(screen,oldMuted);recolor(advanced,oldMuted);recolor(connectionPanel,oldMuted);updateModes();updateThemeButtons();
        for(int i=0;i<4;i++){navLabels[i].setTextColor(i==page?ACCENT:MUTED);navIcons[i].invalidate();}
    }
    private void recolor(View v,int oldMuted){
        Object tag=v.getTag();
        if("screen".equals(tag))v.setBackgroundColor(BG);
        else if("flat-card".equals(tag))v.setBackgroundColor(CARD);
        else if("card".equals(tag))v.setBackground(shape(CARD,12,BORDER));
        else if("tile".equals(tag))v.setBackground(shape(RAISED,8,0));
        else if("pill".equals(tag))v.setBackground(shape(RAISED,16,BORDER));
        if(v instanceof EditText){EditText e=(EditText)v;e.setTextColor(TEXT);e.setHintTextColor(MUTED);e.setBackground(shape(BG,8,BORDER));e.setPadding(dp(12),dp(10),dp(12),dp(10));}
        else if(v instanceof CompoundButton){CompoundButton b=(CompoundButton)v;b.setTextColor(TEXT);b.setButtonTintList(new android.content.res.ColorStateList(new int[][]{new int[]{android.R.attr.state_checked},new int[]{}},new int[]{ACCENT,MUTED}));}
        else if(v instanceof Button){styleButton((Button)v,"primary".equals(tag));}
        else if(v instanceof TextView){TextView t=(TextView)v;t.setTextColor(t.getCurrentTextColor()==oldMuted?MUTED:TEXT);}
        if(v instanceof android.view.ViewGroup){android.view.ViewGroup g=(android.view.ViewGroup)v;for(int i=0;i<g.getChildCount();i++)recolor(g.getChildAt(i),oldMuted);}
    }
    private static int clampSpeedMode(int mode){return Math.max(0,Math.min(SPEED_NAMES.length-1,mode));}
    private void selectSpeedMode(int mode){
        if(busy)return;
        chosenSpeedMode=clampSpeedMode(mode);updateModes();saveSpeed();
    }
    private void updateModePill(){
        if(modePill==null)return;
        modePill.setText(SPEED_NAMES[chosenSpeedMode]+"  ▾");
        modePill.setContentDescription("Режим скорости: "+SPEED_NAMES[chosenSpeedMode]+". Выбрать режим");
        modePill.setTextColor(busy?MUTED:TEXT);
        modePill.setBackground(new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(lightTheme?0x18000000:0x22ffffff),shape(RAISED,14,BORDER),null));
    }
    private void styleModeRow(Button b,int mode){
        boolean active=mode==chosenSpeedMode;
        b.setBackground(shape(CARD,10,active?ACCENT:BORDER));b.setTextColor(TEXT);
        b.setGravity(android.view.Gravity.CENTER_VERTICAL|android.view.Gravity.START);
        b.setSelected(active);b.setContentDescription(SPEED_NAMES[mode]+(active?", выбран":""));
    }
    private void updateModes(){
        updateModePill();
        for(int i=0;i<3;i++){Button b=modeButtons[i];if(b!=null)styleModeRow(b,i);}
    }
    private void showSpeedPopup(){
        if(busy)return;
        if(speedPopup!=null&&speedPopup.isShowing()){speedPopup.dismiss();return;}
        LinearLayout panel=column();panel.setBackground(shape(CARD,12,BORDER));panel.setPadding(dp(8),dp(8),dp(8),dp(8));
        final PopupWindow popup=new PopupWindow(panel,Math.min(dp(248),getResources().getDisplayMetrics().widthPixels-dp(32)),-2,true);
        popup.setBackgroundDrawable(new android.graphics.drawable.ColorDrawable(android.graphics.Color.TRANSPARENT));
        popup.setOutsideTouchable(true);popup.setElevation(dp(8));
        for(int i=0;i<SPEED_NAMES.length;i++){
            final int mode=i;Button b=new Button(this);b.setText(SPEED_NAMES[i]);styleButton(b,false);styleModeRow(b,i);
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,-2);lp.setMargins(0,dp(3),0,dp(3));panel.addView(b,lp);
            b.setOnClickListener(v->{selectSpeedMode(mode);popup.dismiss();});
        }
        speedPopup=popup;popup.setOnDismissListener(()->{if(speedPopup==popup)speedPopup=null;});
        popup.showAsDropDown(modePill,0,dp(6),android.view.Gravity.END);
    }
    private void updateCard(){
        if(transferCard==null)return;boolean show=transferring||finishedCard;
        transferCard.setVisibility(show?View.VISIBLE:View.GONE);setupPanel.setVisibility(show?View.GONE:View.VISIBLE);
        transferTitle.setText(verifiedCard?"Передача завершена":paused||remotePaused||finishedCard?"Передача остановлена":"Передача файла");
        pauseButton.setText(paused||finishedCard?"Продолжить":"Пауза");
        pauseButton.setVisibility(verifiedCard?View.GONE:View.VISIBLE);
        pauseButton.setEnabled(finishedCard||transferring&&!remotePaused&&!pausePending&&(paused||canPause));
        cancel.setText(verifiedCard?"Готово":"Отмена");
        if(paused||remotePaused){statSpeed.setText("0");statEta.setText("—");}
    }
    private void togglePause(){
        if(finishedCard){finishedCard=false;hideProgress();if(!activeContact.isEmpty())openContact(activeContact,false);else{status.setText("Обменяйтесь приглашениями для докачки");refresh();showConnection();}return;}
        if(!transferring||remotePaused||pausePending)return;
        paused=!paused;pausePending=paused;nativePause(paused?1:0);updateCard();
    }
    private void cancelCard(){
        if(transferring){nativeCancel();status.setText("Отмена…");}
        else{finishedCard=false;hideProgress();refresh();}
    }
    private void hideProgress(){finishedCard=false;verifiedCard=false;hasProgress=false;canPause=false;progressBar.setProgress(0);progressLabel.setText("");transferPercent.setText("0%");transferAmount.setText("");statSpeed.setText("—");statEta.setText("—");statIntegrity.setText("BLAKE3");}
    private void updateProgress(){
        try{
            String filename=nativeFileName();if(filename!=null&&!filename.isEmpty())transferFile.setText(filename.startsWith("PF_")?filename.substring(3):filename);
            String raw=nativeProgress();if(raw==null||raw.isEmpty())return;
            org.json.JSONObject p=new org.json.JSONObject(raw);hasProgress=true;
            double fraction=p.optDouble("fraction",0),speed=p.optDouble("mbps",0);
            long done=p.optLong("done"),total=p.optLong("total");
            verifiedCard=p.optBoolean("verified");canPause=done<total&&!verifiedCard;
            progressBar.setProgress((int)Math.floor(fraction*1000));
            transferPercent.setText(String.format(java.util.Locale.getDefault(),"%.1f%%",fraction*100));
            transferAmount.setText(formatSize(done)+" / "+formatSize(total));
            if(paused||remotePaused||!transferring)speed=0;
            statSpeed.setText(String.format(java.util.Locale.getDefault(),"%.2f",speed));statIntegrity.setText(verifiedCard?"Проверен":"BLAKE3");
            if(speed<=0||done>=total||!transferring)statEta.setText("—");else{long n=(long)Math.ceil((total-done)/(speed*1e6));statEta.setText(n>=3600?String.format("%d ч %02d мин",n/3600,n%3600/60):String.format("%d мин %02d с",n/60,n%60));}
            progressLabel.setText(p.optString("text",""));updateCard();
        }catch(org.json.JSONException e){android.util.Log.w("Perforator","Invalid progress",e);}
    }
    private String formatSize(long n){
        if(n>=1000000000L)return String.format(java.util.Locale.getDefault(),"%.2f ГБ",n/1e9);
        if(n>=1000000L)return String.format(java.util.Locale.getDefault(),"%.2f МБ",n/1e6);
        if(n>=1000L)return String.format(java.util.Locale.getDefault(),"%.1f КБ",n/1000.0);
        return n+" Б";
    }
    private void displayQr(){
        String encoded=nativeQr(own);
        if(encoded==null||encoded.startsWith("ERROR:")){status.setText(encoded==null?"Ошибка QR":encoded);return;}
        try{
            byte[] bytes=Base64.decode(encoded,Base64.DEFAULT);
            Bitmap bitmap=BitmapFactory.decodeByteArray(bytes,0,bytes.length);
            if(bitmap==null)throw new IOException("Не удалось создать QR");
            ImageView view=new ImageView(this);view.setImageBitmap(bitmap);view.setScaleType(ImageView.ScaleType.FIT_CENTER);view.setAdjustViewBounds(true);
            view.setBackgroundColor(android.graphics.Color.WHITE);view.setPadding(dp(8),dp(8),dp(8),dp(8));
            if(view.getDrawable()!=null)view.getDrawable().setFilterBitmap(false);
            brandedDialog("QR-приглашение","Отсканируйте другим устройством. QR содержит секрет сеанса.",view,null,null,"Закрыть",null);
        }catch(Exception e){status.setText("Ошибка QR: "+e.getMessage());}
    }
    private void scanQr(){
        if(!getPackageManager().hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)){
            status.setText("Камера не обнаружена. Используйте QR с картинки.");return;
        }
        if(checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED){
            requestPermissions(new String[]{Manifest.permission.CAMERA},CAMERA_PERMISSION);return;
        }
        launchScanner();
    }
    private void launchScanner(){
        try{startActivityForResult(new Intent(this,QrScannerActivity.class),SCAN_QR);}
        catch(RuntimeException e){android.util.Log.e("Perforator","Cannot launch scanner",e);status.setText("Не удалось открыть камеру: "+e.getClass().getSimpleName());}
    }
    @Override public void onRequestPermissionsResult(int request,String[] permissions,int[] results){
        super.onRequestPermissionsResult(request,permissions,results);
        if(request==CAMERA_PERMISSION){
            if(results.length>0&&results[0]==PackageManager.PERMISSION_GRANTED)launchScanner();
            else status.setText("Разрешение на камеру не выдано. Разрешите его в настройках Android или используйте QR с картинки.");
        }
    }
    private void applyQr(String value){
        String v=nativeValidateInvite(value,role);
        if(v==null||v.startsWith("ERROR:"))status.setText(v==null?"Некорректный QR":v);
        else{peer.setText(v);status.setText("QR прочитан. Приглашение импортировано.");}
    }
    private void document(String action,int request,String name){Intent i=new Intent(action);i.addCategory(Intent.CATEGORY_OPENABLE);i.setType(request==SAVE_CONFIG?"application/json":request==SAVE_QR?"image/png":(request==LOAD_QR||request==PICK_AVATAR)?"image/*":"*/*");if(name!=null)i.putExtra(Intent.EXTRA_TITLE,name);try{startActivityForResult(i,request);}catch(Exception e){status.setText(e.toString());}}
    private String displayName(Uri u){try(Cursor c=getContentResolver().query(u,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)){if(c!=null&&c.moveToFirst()){String s=c.getString(0);if(s!=null)return s.replaceAll("[\\\\/\\p{Cntrl}]","_");}}catch(Exception ignored){}return "file";}
    private void copyStream(InputStream in,OutputStream out)throws IOException{if(in==null||out==null)throw new IOException("Не удалось открыть файл");byte[] b=new byte[128*1024];int n;while((n=in.read(b))!=-1)out.write(b,0,n);}
    @Override protected void onActivityResult(int request,int result,Intent data){super.onActivityResult(request,result,data);if(request==SCAN_QR){if(result==RESULT_OK&&data!=null){String value=data.getStringExtra(QrScannerActivity.EXTRA_QR);if(value!=null)applyQr(value);}else if(data!=null&&data.hasExtra(QrScannerActivity.EXTRA_ERROR)){status.setText(data.getStringExtra(QrScannerActivity.EXTRA_ERROR));}return;}if(result!=RESULT_OK||data==null||data.getData()==null)return;Uri u=data.getData();String snapshot=own;final int rr=role;File f=received;busy=true;refresh();status.setText("Работа с файлом…");worker.execute(()->{try{
        if(request==PICK_FILE){
            String name=displayName(u);if(name.isEmpty()||name.equals(".")||name.equals(".."))name="file";
            final String chosenName=name;final long size;
            try(ParcelFileDescriptor fd=getContentResolver().openFileDescriptor(u,"r")){size=checkSource(fd);}
            runOnUiThread(()->{selected=u;selectedName=chosenName;fileLabel.setText(chosenName+" · "+formatSize(size)+"\nПрямое чтение, без копии");});
        }
        else if(request==LOAD_CONFIG){try(InputStream in=getContentResolver().openInputStream(u);ByteArrayOutputStream out=new ByteArrayOutputStream()){if(in==null)throw new IOException("Файл не открыт");byte[] buf=new byte[2048];int n;while((n=in.read(buf))!=-1){if(out.size()+n>16384)throw new IOException("Слишком большой файл соединения");out.write(buf,0,n);}String v=new String(out.toByteArray(),StandardCharsets.UTF_8);runOnUiThread(()->peer.setText(v));}}
        else if(request==PICK_AVATAR){
            File tmp=File.createTempFile("avatar-",".img",getCacheDir());
            try{
                try(InputStream in=getContentResolver().openInputStream(u);OutputStream os=new FileOutputStream(tmp)){
                    if(in==null)throw new IOException("Изображение не открыто");byte[] buf=new byte[65536];long total=0;int n;
                    while((n=in.read(buf))!=-1){total+=n;if(total>24L*1024*1024)throw new IOException("Изображение больше 24 МБ");os.write(buf,0,n);}
                }
                String v=nativeContactAvatar(bookPath(),avatarContact,tmp.getAbsolutePath());if(failed(v))throw new IOException(v==null?"Ошибка аватара":v);
            }finally{tmp.delete();}
        }
        else if(request==LOAD_QR){
            File tmp=File.createTempFile("qr-",".img",getCacheDir());
            try {
                try(InputStream in=getContentResolver().openInputStream(u);OutputStream os=new FileOutputStream(tmp)){
                    if(in==null)throw new IOException("Изображение не открыто");byte[] buf=new byte[65536];long total=0;int n;
                    while((n=in.read(buf))!=-1){total+=n;if(total>24L*1024*1024)throw new IOException("Изображение больше 24 МБ");os.write(buf,0,n);}
                }
                String v=nativeReadQr(tmp.getAbsolutePath(),rr);
                if(v==null||v.startsWith("ERROR:"))throw new IOException(v==null?"QR не найден":v);
                runOnUiThread(()->peer.setText(v));
            }finally{tmp.delete();}
        }
        else if(request==SAVE_QR){
            String encoded=nativeQr(snapshot);if(encoded==null||encoded.startsWith("ERROR:"))throw new IOException(encoded==null?"Ошибка QR":encoded);
            try(OutputStream os=getContentResolver().openOutputStream(u,"wt")){if(os==null)throw new IOException("Файл не открыт");os.write(Base64.decode(encoded,Base64.DEFAULT));}
        }
        else if(request==SAVE_CONFIG){try(OutputStream os=getContentResolver().openOutputStream(u,"wt")){if(os==null)throw new IOException("Файл не открыт");os.write(snapshot.getBytes(StandardCharsets.UTF_8));}}
        else if(request==EXPORT_FILE){
            if(f==null||!f.isFile())throw new IOException("Полученный файл не найден");
            exportVerified(f,u);
            runOnUiThread(()->{if(f.equals(received))received=null;});
        }
        runOnUiThread(()->{busy=false;status.setText(request==LOAD_QR?"QR прочитан. Приглашение импортировано.":request==SAVE_QR?"QR сохранён":request==PICK_AVATAR?"Аватар сохранён":request==EXPORT_FILE?"Экспорт проверен; внутренняя копия удалена":"Готово");refresh();if(page==1)showContacts();if(page==2)showStorage();});
    }catch(Exception e){runOnUiThread(()->{busy=false;status.setText("Ошибка: "+e);refresh();});}});}
    @Override protected void onDestroy(){if(speedPopup!=null)speedPopup.dismiss();handler.removeCallbacksAndMessages(null);nativeCancel();worker.shutdown();super.onDestroy();}
}
