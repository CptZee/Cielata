package app.cielata.mobile;

import android.app.*;
import android.webkit.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

final class Torrents {
    private static final ExecutorService worker=Executors.newSingleThreadExecutor();
    private final Activity activity;
    private final WebView web;
    private final File root;
    private volatile Swarm current;
    private volatile boolean destroyed;
    Torrents(Activity a,WebView w){
        activity=a;web=w;root=new File(a.getCacheDir(),"p2p");
        worker.execute(()->Swarm.discard(root));
    }
    private void reply(Swarm s,String event,String data){
        activity.runOnUiThread(()->{
            if(!destroyed&&current==s)web.evaluateJavascript("window.torrentResult("+JSONObject.quote(s.key)+","+JSONObject.quote(event)+","+JSONObject.quote(data)+")",null);
        });
    }
    @JavascriptInterface public synchronized void begin(String id,String hash,String encoded){
        if(destroyed||id==null||!id.matches("[a-f0-9]{32}"))return;
        reset();
        Swarm s=current=new Swarm(root,id);
        activity.runOnUiThread(()->{
            if(destroyed||s!=current||activity.isFinishing())return;
            new AlertDialog.Builder(activity).setTitle("Allow this torrent session?")
              .setMessage("Peer discovery and playback expose your IP address and torrent identifier to other participants. You download and upload pieces using your connection. The selected video may use its full size in temporary storage. Only play content you have permission to share.")
              .setNegativeButton("Cancel",(d,i)->reply(s,"error","Torrent cancelled"))
              .setOnCancelListener(d->reply(s,"error","Torrent cancelled"))
              .setPositiveButton("Allow once",(d,i)->worker.execute(()->run(s,hash,encoded))).show();
        });
    }
    private void run(Swarm s,String hash,String encoded){
        try{
            if(s.stopped)return;
            if(encoded!=null&&!encoded.isEmpty()){
                if(encoded.length()>2800000)throw new IOException();
                hash=Swarm.fromTorrent(android.util.Base64.decode(encoded,0));
            }
            if(hash==null||!hash.matches("[0-9a-fA-F]{40}"))throw new IOException();
            reply(s,"status","Finding peers and loading torrent details…");
            reply(s,"hash",hash);
            s.connect(hash);
            JSONArray videos=new JSONArray();
            for(Map.Entry<Integer,String> item:s.choices().entrySet()){
                if(videos.length()>=500)break;
                videos.put(new JSONObject().put("index",item.getKey()).put("name",item.getValue()).put("size",s.info.files().fileSize(item.getKey())));
            }
            if(videos.length()==0){reply(s,"error","No supported video in this torrent.");return;}
            reply(s,"files",videos.toString());
            for(int n=0;n<1200&&!s.stopped&&s.selected<0;n++)Thread.sleep(100);
            if(s.stopped)return;
            if(s.selected<0){reply(s,"error","File selection timed out.");return;}
            try{s.select(s.selected);}catch(IOException e){reply(s,"error","Check available storage and the selected file.");return;}
            reply(s,"ready",s.file.getName());
            while(!s.stopped){
                if(s.stats){
                    org.libtorrent4j.TorrentStatus status=s.handle.status();
                    reply(s,"stats",status.numPeers()+","+status.downloadRate()+","+status.uploadRate());
                }
                for(int i=0;i<10&&!s.stopped;i++)Thread.sleep(100);
            }
        }catch(Exception|LinkageError e){
            reply(s,"error","Torrent unavailable. Check the public v1 hash, peers and connection.");
        }finally{s.shutdown();}
    }
    @JavascriptInterface public void statistics(String key,boolean enabled){
        Swarm s=current;if(s!=null&&s.key.equals(key))s.stats=enabled;
    }
    @JavascriptInterface public void select(String key,int index){
        Swarm s=current;if(s!=null&&s.key.equals(key)&&!s.stopped&&s.selected<0)s.selected=index;
    }
    @JavascriptInterface public synchronized void stop(String key){
        if(current!=null&&current.key.equals(key))reset();
    }
    @JavascriptInterface public synchronized void reset(){
        if(current!=null)current.stopped=true;
        current=null;
    }
    void destroy(){destroyed=true;reset();}
    WebResourceResponse serve(String key,WebResourceRequest request){
        Swarm s=current;
        try{
            if(s==null||!s.ready||s.stopped||!s.key.equals(key)||request.isForMainFrame()||!"GET".equals(request.getMethod()))throw new IOException();
            long start=0,end=s.size-1;
            boolean partial=false;
            for(Map.Entry<String,String> h:request.getRequestHeaders().entrySet()){
                if(!"range".equalsIgnoreCase(h.getKey()))continue;
                if(!h.getValue().matches("bytes=[0-9]+-[0-9]*"))throw new IOException();
                String[] parts=h.getValue().substring(6).split("-");
                start=Long.parseLong(parts[0]);
                if(parts.length>1)end=Math.min(end,Long.parseLong(parts[1]));
                partial=true;
            }
            Map<String,String> headers=new HashMap<>();
            headers.put("Cache-Control","no-store");
            headers.put("Accept-Ranges","bytes");
            headers.put("X-Content-Type-Options","nosniff");
            headers.put("Content-Length",Long.toString(end-start+1));
            if(partial)headers.put("Content-Range","bytes "+start+"-"+end+"/"+s.size);
            return new WebResourceResponse(s.mime,null,partial?206:200,partial?"Partial Content":"OK",headers,s.stream(start,end));
        }catch(Exception e){
            return new WebResourceResponse("text/plain","UTF-8",404,"Unavailable",null,new ByteArrayInputStream(new byte[0]));
        }
    }
}