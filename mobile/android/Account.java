package app.cielata.mobile;

import android.app.Activity;
import android.app.AlertDialog;
import android.text.InputType;
import android.webkit.*;
import android.widget.*;
import java.io.*;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.*;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONObject;

final class Account {
    private static final String ORIGIN="https://ep-ancient-salad-bi5rbwtl.neonauth.c-5.ap-southeast-1.aws.neon.tech";
    private static final String AUTH=ORIGIN+"/neondb/auth/";
    private static final String API="https://br-little-recipe-bi34ixv0-library.compute.c-5.ap-southeast-1.aws.neon.tech/";
    private static final String COOKIE="__Secure-neon-auth.session_token=";
    private final Activity activity;
    private final WebView view;
    private final ExecutorService jobs=Executors.newFixedThreadPool(3);
    private volatile String token;
    private volatile int epoch;
    Account(Activity activity,WebView view){this.activity=activity;this.view=view;}

    private void reply(int id,int generation,int status,String result){
        String quoted=JSONObject.quote(result).replace("\u2028","\\u2028").replace("\u2029","\\u2029");
        activity.runOnUiThread(()->{
            if(!activity.isDestroyed() && generation==epoch)
                view.evaluateJavascript("window.serviceReply("+id+","+status+","+quoted+")",null);
        });
    }

    @JavascriptInterface public void news(int id,boolean variety,boolean tv){
        int generation=epoch;
        jobs.execute(()->{
            HttpsURLConnection conn=null;
            try{
                String host=variety?"variety.com":"deadline.com";
                conn=(HttpsURLConnection)new URL("https://"+host+"/v/"+(tv?"tv":"film")+"/feed/").openConnection();
                conn.setInstanceFollowRedirects(false);
                conn.setConnectTimeout(8000);conn.setReadTimeout(10000);
                if(conn.getResponseCode()!=200)throw new IOException();
                try(InputStream in=conn.getInputStream()){
                    ByteArrayOutputStream bytes=new ByteArrayOutputStream();
                    byte[] buffer=new byte[8192];int n;
                    while((n=in.read(buffer))!=-1){
                        if(bytes.size()+n>2097152)throw new IOException();
                        bytes.write(buffer,0,n);
                    }
                    reply(id,generation,200,new JSONObject().put("xml",bytes.toString("UTF-8")).toString());
                }
            }catch(Exception e){reply(id,generation,503,"");}
            finally{if(conn!=null)conn.disconnect();}
        });
    }
    @JavascriptInterface public void article(String raw){
        try{
            java.net.URI uri=new java.net.URI(raw);
            if(!"https".equals(uri.getScheme()) || uri.getUserInfo()!=null || uri.getPort()!=-1 ||
               !Arrays.asList("variety.com","deadline.com","www.variety.com","www.deadline.com").contains(uri.getHost()))return;
            activity.runOnUiThread(()->{
                try{
                    activity.startActivity(new android.content.Intent(android.content.Intent.ACTION_VIEW,android.net.Uri.parse(raw)));
                }catch(android.content.ActivityNotFoundException ignored){}
            });
        }catch(Exception ignored){}
    }
    @JavascriptInterface public void login(int id,boolean create) {
        int generation=epoch;
        activity.runOnUiThread(()->{
            if(generation!=epoch || activity.isFinishing())return;
            LinearLayout form=new LinearLayout(activity);
            form.setOrientation(LinearLayout.VERTICAL);
            int p=(int)(20*activity.getResources().getDisplayMetrics().density);
            form.setPadding(p,0,p,0);
            EditText email=new EditText(activity), password=new EditText(activity);
            email.setHint("Email address");
            email.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS);
            password.setHint("Password");
            password.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD);
            form.addView(email);form.addView(password);
            new AlertDialog.Builder(activity).setTitle(create?"Create a Cielata account":"Sign in to Cielata")
                .setMessage("Optional. Your email and password go to Cielata’s Neon Auth service. Your session ends on profile switch or app restart. Library sharing is separate.")
                .setView(form).setNegativeButton("Cancel",(d,w)->reply(id,generation,0,""))
                .setOnCancelListener(d->reply(id,generation,0,""))
                .setPositiveButton(create?"Create":"Sign in",(d,w)->{
                    try{
                        JSONObject body=new JSONObject().put("email",email.getText().toString().trim())
                            .put("password",password.getText().toString()).put("name","Cielata viewer");
                        password.setText("");
                        jobs.execute(()->execute(id,generation,create?"sign-up/email":"sign-in/email",body.toString(),null));
                    }catch(Exception e){reply(id,generation,400,"");}
                }).show();
        });
    }
    @JavascriptInterface public synchronized void logout(){
        String old=token;token=null;int generation=++epoch;
        if(old!=null)jobs.execute(()->execute(-1,generation,"sign-out","{}",old));
    }
    void destroy(){logout();jobs.shutdown();}
    @JavascriptInterface public void call(int id,String path,String data){
        int generation=epoch;
        String session=token;
        if(session==null){reply(id,generation,401,"");return;}
        if(!Arrays.asList("","discussion","timings","community","room").contains(path)
           || data.length()>2097152){reply(id,generation,400,"");return;}
        jobs.execute(()->execute(id,generation,path,data,session));
    }
    private void execute(int id,int generation,String path,String data,String session){
        boolean auth=path.startsWith("sign-");
        String key=UUID.randomUUID().toString().replace("-","");
        boolean write=!data.isEmpty();
        for(int attempt=0;attempt<2;attempt++){
            if(generation!=epoch && id!=-1)return;
            HttpsURLConnection conn=null;
            try{
                URL url=new URL((auth?AUTH:API+(attempt==0?"":"retry/"))+path);
                conn=(HttpsURLConnection)url.openConnection();
                conn.setInstanceFollowRedirects(false);
                conn.setConnectTimeout(8000);conn.setReadTimeout(16000);conn.setUseCaches(false);
                if(auth){
                    conn.setRequestProperty("Origin",ORIGIN);
                    if(session!=null)conn.setRequestProperty("Cookie",COOKIE+session);
                }else{
                    conn.setRequestProperty("Authorization","Bearer "+session);
                    if(write)conn.setRequestProperty("Idempotency-Key",key);
                }
                if(write){
                    conn.setRequestMethod(path.isEmpty()?"PUT":"POST");
                    conn.setRequestProperty("Content-Type","application/json");
                    conn.setDoOutput(true);
                    byte[] bytes=data.getBytes(StandardCharsets.UTF_8);
                    conn.setFixedLengthStreamingMode(bytes.length);
                    try(OutputStream out=conn.getOutputStream()){out.write(bytes);}
                }
                int code=conn.getResponseCode();
                if(id==-1)return;
                if(code<200 || code>=300){
                    if(code>=502 && code<=504 && attempt==0 && write && !auth)continue;
                    reply(id,generation,code,"");return;
                }
                if(auth){
                    for(Map.Entry<String,List<String>> h:conn.getHeaderFields().entrySet()){
                        if(!"Set-Cookie".equalsIgnoreCase(h.getKey()))continue;
                        for(String value:h.getValue()){
                            if(!value.startsWith(COOKIE))continue;
                            String candidate=value.substring(COOKIE.length()).split(";",2)[0];
                            if(!candidate.matches("[a-zA-Z0-9%._~+=/-]{10,4096}"))continue;
                            synchronized(this){if(generation==epoch)token=candidate;}
                            reply(id,generation,200,"{}");return;
                        }
                    }
                    reply(id,generation,401,"");return;
                }
                try(InputStream in=conn.getInputStream()){
                    ByteArrayOutputStream bytes=new ByteArrayOutputStream();
                    byte[] buffer=new byte[8192];int n;
                    while((n=in.read(buffer))!=-1){
                        if(bytes.size()+n>4194304)throw new IOException();
                        bytes.write(buffer,0,n);
                    }
                    reply(id,generation,200,bytes.toString("UTF-8"));return;
                }
            }catch(Exception e){
                if(auth||!write||attempt>0){if(id!=-1)reply(id,generation,503,"");return;}
            }finally{if(conn!=null)conn.disconnect();}
        }
    }
}