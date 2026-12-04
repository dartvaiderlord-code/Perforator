package io.perforator.app;

import android.Manifest;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Bundle;
import android.os.SystemClock;
import android.util.Log;
import android.util.Size;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;
import androidx.activity.ComponentActivity;
import androidx.camera.core.Camera;
import androidx.camera.core.CameraSelector;
import androidx.camera.core.ImageAnalysis;
import androidx.camera.core.ImageProxy;
import androidx.camera.core.Preview;
import androidx.camera.lifecycle.ProcessCameraProvider;
import androidx.camera.view.PreviewView;
import androidx.core.content.ContextCompat;
import com.google.common.util.concurrent.ListenableFuture;
import com.google.zxing.BarcodeFormat;
import com.google.zxing.BinaryBitmap;
import com.google.zxing.DecodeHintType;
import com.google.zxing.MultiFormatReader;
import com.google.zxing.PlanarYUVLuminanceSource;
import com.google.zxing.ReaderException;
import com.google.zxing.common.HybridBinarizer;
import java.nio.ByteBuffer;
import java.util.Collections;
import java.util.EnumMap;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;

/** CameraX owns the camera lifecycle. Frames are decoded locally and never saved. */
public final class QrScannerActivity extends ComponentActivity {
    public static final String EXTRA_QR="io.perforator.app.QR";
    public static final String EXTRA_ERROR="io.perforator.app.CAMERA_ERROR";
    private static final String TAG="PerforatorQR";
    private final AtomicBoolean finished=new AtomicBoolean(false);
    private final ExecutorService decoder=Executors.newSingleThreadExecutor();
    private final MultiFormatReader reader=new MultiFormatReader();
    private PreviewView previewView;
    private TextView status;
    private Button torch;
    private ProcessCameraProvider provider;
    private ImageAnalysis analysis;
    private Camera camera;
    private byte[] luminance;
    private long lastFrame;
    private int consecutiveErrors;
    private boolean torchOn;

    @Override protected void onCreate(Bundle saved){
        super.onCreate(saved);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        setResult(RESULT_CANCELED);
        if(checkSelfPermission(Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED){
            fail("Нет разрешения на камеру",null);return;
        }
        try {
            LinearLayout root=new LinearLayout(this);
            root.setOrientation(LinearLayout.VERTICAL);
            status=new TextView(this);
            int pad=(int)(12*getResources().getDisplayMetrics().density);
            status.setPadding(pad,pad,pad,pad);
            status.setText("Открытие камеры…");
            root.addView(status);
            previewView=new PreviewView(this);
            // TextureView avoids device-specific SurfaceView overlay issues.
            previewView.setImplementationMode(PreviewView.ImplementationMode.COMPATIBLE);
            previewView.setScaleType(PreviewView.ScaleType.FIT_CENTER);
            root.addView(previewView,new LinearLayout.LayoutParams(-1,0,1f));
            torch=new Button(this);torch.setText("Фонарик");torch.setEnabled(false);
            torch.setOnClickListener(v->{
                if(camera==null)return;
                boolean next=!torchOn;
                try{
                    ListenableFuture<Void> f=camera.getCameraControl().enableTorch(next);
                    f.addListener(()->{try{f.get();torchOn=next;torch.setText(next?"Выключить фонарик":"Фонарик");}catch(Exception e){Log.w(TAG,"Torch unavailable",e);status.setText("Фонарик недоступен");}},ContextCompat.getMainExecutor(this));
                }catch(RuntimeException e){Log.w(TAG,"Torch unavailable",e);}
            });root.addView(torch);
            Button close=new Button(this);close.setText("Отмена");close.setOnClickListener(v->finish());root.addView(close);
            setContentView(root);
            EnumMap<DecodeHintType,Object> hints=new EnumMap<>(DecodeHintType.class);
            hints.put(DecodeHintType.POSSIBLE_FORMATS,Collections.singletonList(BarcodeFormat.QR_CODE));
            hints.put(DecodeHintType.TRY_HARDER,Boolean.TRUE);
            hints.put(DecodeHintType.CHARACTER_SET,"UTF-8");
            reader.setHints(hints);
            startCamera();
        }catch(RuntimeException|LinkageError e){fail("Не удалось создать экран камеры",e);}
    }

    private void startCamera(){
        ListenableFuture<ProcessCameraProvider> future=ProcessCameraProvider.getInstance(this);
        future.addListener(()->{
            if(finished.get()||isFinishing()||isDestroyed())return;
            try{
                provider=future.get();
                CameraSelector selector;
                if(provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA))selector=CameraSelector.DEFAULT_BACK_CAMERA;
                else if(provider.hasCamera(CameraSelector.DEFAULT_FRONT_CAMERA))selector=CameraSelector.DEFAULT_FRONT_CAMERA;
                else {fail("На устройстве нет доступной камеры",null);return;}
                Preview preview=new Preview.Builder().build();
                preview.setSurfaceProvider(previewView.getSurfaceProvider());
                analysis=new ImageAnalysis.Builder()
                    .setTargetResolution(new Size(1280,720))
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build();
                analysis.setAnalyzer(decoder,this::decode);
                camera=provider.bindToLifecycle(this,selector,preview,analysis);
                torch.setEnabled(camera.getCameraInfo().hasFlashUnit());
                status.setText("Наведите камеру на QR другого устройства. Держите код целиком в кадре.");
                camera.getCameraInfo().getCameraState().observe(this,state->{
                    if(state.getError()!=null&&!finished.get()){
                        int code=state.getError().getCode();
                        Log.w(TAG,"Camera state error "+code);
                        status.setText("Камера недоступна (код "+code+"). Закройте другие приложения с камерой или нажмите «Отмена».");
                    }
                });
            }catch(Exception|LinkageError e){fail("Не удалось запустить камеру",e);}
        },ContextCompat.getMainExecutor(this));
    }

    private void decode(ImageProxy frame){
        try {
            if(finished.get())return;
            long now=SystemClock.elapsedRealtime();
            if(now-lastFrame<120)return;
            lastFrame=now;
            int width=frame.getWidth(),height=frame.getHeight();
            if(width<=0||height<=0||(long)width*height>12_000_000L)return;
            ImageProxy.PlaneProxy plane=frame.getPlanes()[0];
            ByteBuffer buffer=plane.getBuffer().duplicate();
            int row=plane.getRowStride(),pixel=plane.getPixelStride(),base=buffer.position();
            long end=(long)base+(long)(height-1)*row+(long)(width-1)*pixel;
            if(row<=0||pixel<=0||end>=buffer.limit())return;
            int size=width*height;
            if(luminance==null||luminance.length!=size)luminance=new byte[size];
            for(int y=0;y<height;y++){
                int offset=base+y*row;
                if(pixel==1){buffer.position(offset);buffer.get(luminance,y*width,width);}
                else for(int x=0;x<width;x++)luminance[y*width+x]=buffer.get(offset+x*pixel);
            }
            PlanarYUVLuminanceSource source=new PlanarYUVLuminanceSource(luminance,width,height,0,0,width,height,false);
            String value;
            try{value=reader.decodeWithState(new BinaryBitmap(new HybridBinarizer(source))).getText();}
            catch(ReaderException e){return;}
            finally{reader.reset();}
            if(value!=null&&!value.isEmpty()&&value.length()<=16384&&finished.compareAndSet(false,true)){
                runOnUiThread(()->{
                    if(isFinishing()||isDestroyed())return;
                    setResult(RESULT_OK,new Intent().putExtra(EXTRA_QR,value));finish();
                });
            }
            consecutiveErrors=0;
        }catch(RuntimeException e){
            Log.w(TAG,"QR frame processing failed",e);
            if(++consecutiveErrors>=5)runOnUiThread(()->fail("Ошибка обработки кадров камеры",e));
        }finally{
            frame.close();
        }
    }

    private void fail(String message,Throwable error){
        if(error!=null)Log.e(TAG,message,error);
        if(!finished.compareAndSet(false,true))return;
        String detail=message+(error==null?"":" ("+error.getClass().getSimpleName()+")")+". Используйте QR с картинки или попробуйте снова.";
        setResult(RESULT_CANCELED,new Intent().putExtra(EXTRA_ERROR,detail));
        finish();
    }
    @Override protected void onDestroy(){
        finished.set(true);
        if(analysis!=null)analysis.clearAnalyzer();
        if(provider!=null)try{provider.unbindAll();}catch(RuntimeException e){Log.w(TAG,"Camera cleanup",e);}
        decoder.shutdown();
        super.onDestroy();
    }
}
