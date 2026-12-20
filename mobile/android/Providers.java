package app.cielata.mobile;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.DialogInterface;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import android.webkit.*;
import java.net.*;
import java.io.*;
import java.security.KeyStore;
import java.util.*;
import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;
import javax.net.ssl.HttpsURLConnection;
import java.nio.charset.StandardCharsets;

final class Providers {
    private final Activity activity;
    private final WebView view;
    private final Set<String> approved = new HashSet<>();
    private final Map<String,URL> grants = new java.util.concurrent.ConcurrentHashMap<>();
    private int generation;
    Providers(Activity activity, WebView view) {this.activity=activity;this.view=view;}

    // Only encrypted configuration lives in localStorage. Host grants are never persisted.
    private SecretKey key() throws Exception {
        KeyStore store=KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        String alias="cielata-manifests";
        if(store.containsAlias(alias))return (SecretKey)store.getKey(alias,null);
        KeyGenerator generator=KeyGenerator.getInstance("AES","AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(alias,KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return generator.generateKey();
    }
    @JavascriptInterface public String seal(String profile,String input) {
        try {
            if(input.length()>4096)return "";
            Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.ENCRYPT_MODE,key());
            cipher.updateAAD(profile.getBytes(StandardCharsets.UTF_8));
            return Base64.encodeToString(cipher.getIV(),Base64.NO_WRAP)+"."+
                Base64.encodeToString(cipher.doFinal(input.getBytes(StandardCharsets.UTF_8)),Base64.NO_WRAP);
        } catch(Exception e){return "";}
    }
    @JavascriptInterface public String open(String profile,String value) {
        try {
            String[] parts=value.split("[.]");
            Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.DECRYPT_MODE,key(),new GCMParameterSpec(128,Base64.decode(parts[0],Base64.NO_WRAP)));
            cipher.updateAAD(profile.getBytes(StandardCharsets.UTF_8));
            return new String(cipher.doFinal(Base64.decode(parts[1],Base64.NO_WRAP)),StandardCharsets.UTF_8);
        } catch(Exception e){return "";}
    }
    @JavascriptInterface public void reset() {
        activity.runOnUiThread(()->{generation++;cancelDownload();approved.clear();grants.clear();});
    }
    @JavascriptInterface public void release(String token){grants.remove(token);}
    private void reply(int id,String token){
        view.evaluateJavascript("window.providerResult("+id+",'"+token+"')",null);
    }
    @JavascriptInterface public void external(String raw){
        activity.runOnUiThread(()->{
            try{
                URL target=Endpoint.parse(raw,true);
                int epoch=generation;
                new AlertDialog.Builder(activity)
                    .setTitle("Open "+target.getHost()+"?")
                    .setMessage("This link leaves Cielata. Your browser or another app will receive the provider link.")
                    .setNegativeButton("Cancel",null)
                    .setPositiveButton("Open once",(dialog,button)->{
                        if(epoch!=generation)return;
                        try{
                            activity.startActivity(new android.content.Intent(android.content.Intent.ACTION_VIEW,android.net.Uri.parse(target.toString()))
                                .addCategory(android.content.Intent.CATEGORY_BROWSABLE));
                        }catch(Exception e){android.widget.Toast.makeText(activity,"Cannot open provider",0).show();}
                    }).show();
            }catch(Exception e){android.widget.Toast.makeText(activity,"Unsupported provider link",0).show();}
        });
    }
    @JavascriptInterface public void authorize(int id,String raw,boolean media){
        grant(id,raw,media,false);
    }
    @JavascriptInterface public void caption(int id,String raw){grant(id,raw,false,true);}
    private void grant(int id,String raw,boolean media,boolean caption){
        activity.runOnUiThread(()->{
            try{
                URL target=Endpoint.parse(raw,media||caption);
                String host=target.getHost();
                String scope=(caption?"caption:":media?"media:":"provider:")+host;
                int epoch=generation;
                Runnable allow=()->{
                    if(epoch!=generation || grants.size()>=32){reply(id,"");return;}
                    approved.add(scope);
                    String token=(media?"video-":"json-")+UUID.randomUUID();
                    grants.put(token,target);reply(id,token);
                };
                if(approved.contains(scope)){allow.run();return;}
                new AlertDialog.Builder(activity)
                    .setTitle(caption?"Allow subtitle host?":media?"Allow playback host?":"Allow add-on provider?")
                    .setMessage(host+"\n\n"+(caption?"This host receives your IP address and subtitle request.":media?"This host receives your IP address and video requests.":"This provider receives your IP address, manifest settings and requested movie or episode IDs.")+" Approval ends when you switch profiles or restart the app.")
                    .setNegativeButton("Cancel",(d,w)->reply(id,""))
                    .setPositiveButton("Allow this session",(d,w)->allow.run())
                    .setOnCancelListener(d->reply(id,"")).show();
            }catch(Exception e){reply(id,"");}
        });
    }
    private final java.util.concurrent.atomic.AtomicBoolean busy=new java.util.concurrent.atomic.AtomicBoolean();
    private volatile boolean cancelled;

    private File videoFile(String file){
        if(!file.matches("[a-f0-9-]{36}[.](mp4|webm)"))throw new IllegalArgumentException();
        return new File(activity.getFilesDir(),file);
    }
    @JavascriptInterface public boolean removeVideo(String file){
        File video=videoFile(file);return !video.exists()||video.delete();
    }
    @JavascriptInterface public void cancelDownload(){cancelled=true;}
    @JavascriptInterface public boolean download(int id,String token){
        URL target=grants.remove(token);
        if(target==null || !token.startsWith("video-") || !busy.compareAndSet(false,true))return false;
        cancelled=false;
        new Thread(()->{
            File temp=null;
            String result="";
            HttpsURLConnection source=null;
            try{
                for(InetAddress ip:InetAddress.getAllByName(target.getHost()))Endpoint.check(ip);
                source=(HttpsURLConnection)target.openConnection();
                source.setInstanceFollowRedirects(false);
                source.setUseCaches(false);source.setConnectTimeout(8000);source.setReadTimeout(16000);
                source.setRequestProperty("Accept-Encoding","identity");
                if(source.getResponseCode()!=200)throw new IOException();
                String type=source.getContentType();
                long length=source.getContentLengthLong();
                File root=activity.getFilesDir();
                if(type==null || (!type.startsWith("video/mp4")&&!type.startsWith("video/webm")) ||
                    length<1 || length>root.getUsableSpace()-268435456L)throw new IOException();
                String name=UUID.randomUUID()+(type.startsWith("video/webm")?".webm":".mp4");
                temp=File.createTempFile("cielata-",".part",root);
                try(InputStream in=source.getInputStream();FileOutputStream out=new FileOutputStream(temp)){
                    byte[] buf=new byte[65536];long total=0,previous=0;int n;
                    while((n=in.read(buf))!=-1){
                        total+=n;
                        if(cancelled||total>length)throw new IOException();
                        out.write(buf,0,n);
                        long now=System.currentTimeMillis();
                        if(now-previous>750){
                            previous=now;
                            int percent=(int)(total*100.0/length);
                            activity.runOnUiThread(()->{
                                if(!activity.isDestroyed())view.evaluateJavascript("window.videoProgress("+id+","+percent+")",null);
                            });
                        }
                    }
                    if(total!=length)throw new IOException();
                }
                if(cancelled||!temp.renameTo(videoFile(name)))throw new IOException();
                result=name;
            }catch(Exception ignored){}finally{
                if(temp!=null)temp.delete();
                if(source!=null)source.disconnect();
                busy.set(false);
                final String name=result;
                activity.runOnUiThread(()->{
                    if(!activity.isDestroyed())reply(id,name);
                });
            }
        },"Cielata download").start();
        return true;
    }

    WebResourceResponse offline(String file,WebResourceRequest request){
        try{
            File video=videoFile(file);
            long length=video.length(),start=0,end=length-1;
            boolean partial=false;
            if(length<1 || request.isForMainFrame())throw new IOException();
            for(Map.Entry<String,String> h:request.getRequestHeaders().entrySet()){
                if(!"range".equalsIgnoreCase(h.getKey()))continue;
                if(!h.getValue().matches("bytes=[0-9]+-[0-9]*"))throw new IOException();
                String[] parts=h.getValue().substring(6).split("-");
                start=Long.parseLong(parts[0]);
                if(parts.length>1)end=Math.min(end,Long.parseLong(parts[1]));
                if(start>end)throw new IOException();
                partial=true;
            }
            Map<String,String> headers=new HashMap<>();
            headers.put("Accept-Ranges","bytes");
            headers.put("Content-Length",Long.toString(end-start+1));
            headers.put("Cache-Control","no-store");
            headers.put("X-Content-Type-Options","nosniff");
            if(partial)headers.put("Content-Range","bytes "+start+"-"+end+"/"+length);
            final long size=end-start+1;
            FileInputStream input=new FileInputStream(video);
            input.getChannel().position(start);
            InputStream body=new FilterInputStream(input){
                long left=size;
                @Override public int read() throws IOException{
                    if(left==0)return -1;
                    int n=super.read();if(n!=-1)left--;return n;
                }
                @Override public int read(byte[] b,int off,int len)throws IOException{
                    if(left==0)return -1;
                    int n=super.read(b,off,(int)Math.min(len,left));if(n>0)left-=n;return n;
                }
            };
            return new WebResourceResponse(file.endsWith(".webm")?"video/webm":"video/mp4",null,
                partial?206:200,partial?"Partial Content":"OK",headers,body);
        }catch(Exception e){return new WebResourceResponse("text/plain","UTF-8",404,"Unavailable",Collections.emptyMap(),null);}
    }
    WebResourceResponse fetch(String token,WebResourceRequest request) {
        URL target=grants.get(token);
        boolean torrent=target!=null&&token.startsWith("video-")&&target.getPath().toLowerCase(Locale.ROOT).endsWith(".torrent");
        boolean media=token.startsWith("video-")&&!torrent;
        HttpsURLConnection connection=null;
        try{
            if(target==null || request.isForMainFrame() || !"GET".equals(request.getMethod()))throw new IOException();
            for(InetAddress ip:InetAddress.getAllByName(target.getHost()))Endpoint.check(ip);
            connection=(HttpsURLConnection)target.openConnection();
            connection.setInstanceFollowRedirects(false);
            connection.setUseCaches(false);
            connection.setConnectTimeout(8000);
            connection.setReadTimeout(16000);
            connection.setRequestProperty("Accept-Encoding","identity");
            for(Map.Entry<String,String> h:request.getRequestHeaders().entrySet()){
                if(media && "range".equalsIgnoreCase(h.getKey()) && h.getValue().matches("bytes=[0-9]+-[0-9]*"))
                    connection.setRequestProperty("Range",h.getValue());
            }
            int status=connection.getResponseCode();
            if(status!=200 && !(media && status==206))throw new IOException();
            String mime=media?connection.getContentType():torrent?"application/x-bittorrent":"application/json";
            if(media){
                if(mime==null || mime.startsWith("application/octet-stream"))
                    mime=target.getPath().endsWith(".webm")?"video/webm":"video/mp4";
                mime=mime.split(";")[0].toLowerCase(Locale.ROOT);
                if(!mime.startsWith("video/"))throw new IOException();
            }
            Map<String,String> headers=new HashMap<>();
            headers.put("Cache-Control","no-store");
            headers.put("X-Content-Type-Options","nosniff");
            headers.put("Content-Security-Policy","default-src 'none'");
            for(String name:new String[]{"Content-Range","Accept-Ranges","Content-Length"}){
                String value=connection.getHeaderField(name);
                if(value!=null)headers.put(name,value);
            }
            InputStream body;
            if(media){
                final HttpsURLConnection source=connection;
                body=new FilterInputStream(source.getInputStream()){
                    @Override public void close()throws IOException{
                        try{super.close();}finally{source.disconnect();}
                    }
                };
            }else{
                ByteArrayOutputStream bytes=new ByteArrayOutputStream();
                try(InputStream input=connection.getInputStream()){
                    byte[] buffer=new byte[8192];int n;
                    while((n=input.read(buffer))!=-1){
                        if(bytes.size()+n>2097152)throw new IOException();
                        bytes.write(buffer,0,n);
                    }
                }
                body=new ByteArrayInputStream(bytes.toByteArray());
                connection.disconnect();
            }
            return new WebResourceResponse(mime,(media||torrent)?null:"UTF-8",status,status==206?"Partial Content":"OK",headers,body);
        }catch(Exception e){
            if(connection!=null)connection.disconnect();
            return new WebResourceResponse("text/plain","UTF-8",502,"Unavailable",Collections.emptyMap(),null);
        }
    }
}