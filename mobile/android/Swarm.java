package app.cielata.mobile;

import java.io.*;
import java.util.*;
import org.libtorrent4j.*;
import org.libtorrent4j.swig.settings_pack;

// One disposable session. Only the canonical v1 hash reaches the swarm.
final class Swarm {
    final File dir;
    final String key;
    volatile boolean stopped;
    volatile int selected=-1;
    volatile boolean ready,stats;
    SessionManager manager;
    TorrentHandle handle;
    TorrentInfo info;
    File file;
    long size,offset;
    int piece;
    String mime;

    Swarm(File root,String key){this.key=key;dir=new File(root,key);}
    static String fromTorrent(byte[] bytes)throws IOException{
        if(bytes.length>2097152)throw new IOException();
        TorrentInfo t=new TorrentInfo(bytes);
        if(!t.isValid()||!t.swig().v1()||t.isPrivate())throw new IOException();
        return t.infoHash().toHex();
    }
    void connect(String hash)throws Exception{
        connect(hash,0);
    }
    void connect(String hash,int fixturePort)throws Exception{
        if(!hash.matches("[a-fA-F0-9]{40}")||!dir.mkdirs())throw new IOException();
        SettingsPack settings=new SettingsPack();
        settings.setEnableDht(fixturePort==0);
        if(fixturePort!=0)settings.listenInterfaces("127.0.0.1:0");
        settings.setEnableLsd(false);
        settings.setBoolean(settings_pack.bool_types.enable_upnp.swigValue(),false);
        settings.setBoolean(settings_pack.bool_types.enable_natpmp.swigValue(),false);
        settings.setBoolean(settings_pack.bool_types.ssrf_mitigation.swigValue(),true);
        settings.connectionsLimit(45);
        manager=new SessionManager();
        manager.start(new SessionParams(settings));
        Sha1Hash id=Sha1Hash.parseHex(hash);
        manager.download("magnet:?xt=urn:btih:"+hash,dir,TorrentFlags.DEFAULT_DONT_DOWNLOAD);
        for(int n=0;n<360&&!stopped;n++){
            handle=manager.find(id);
            if(fixturePort!=0&&n%8==1&&handle!=null&&handle.isValid())
                handle.swig().connect_peer(new TcpEndpoint("127.0.0.1",fixturePort).swig());
            if(handle!=null&&handle.isValid()&&handle.status().hasMetadata()){
                info=handle.torrentFile();
                if(info!=null&&info.isValid()&&!info.isPrivate()&&info.numFiles()<=4096)return;
                throw new IOException();
            }
            Thread.sleep(250);
        }
        throw new IOException();
    }
    Map<Integer,String> choices()throws IOException{
        Map<Integer,String> videos=new LinkedHashMap<>();
        FileStorage fs=info.files();
        for(int i=0;i<fs.numFiles();i++){
            if(fs.fileFlags(i).and_(FileStorage.FLAG_SYMLINK).to_int()!=0)throw new IOException();
            String path=fs.filePath(i);
            if(!new File(dir,path).getCanonicalPath().startsWith(dir.getCanonicalPath()+File.separator))throw new IOException();
            if(fs.fileSize(i)>0&&path.matches("(?i).+\\.(mp4|m4v|webm|mkv)"))videos.put(i,new File(path).getName());
        }
        return videos;
    }
    void select(int index)throws IOException{
        if(!choices().containsKey(index))throw new IOException();
        FileStorage fs=info.files();
        size=fs.fileSize(index);offset=fs.fileOffset(index);piece=info.pieceLength();
        if(size>dir.getUsableSpace()-128L*1024*1024||piece<=0)throw new IOException();
        file=new File(dir,fs.filePath(index));
        String name=file.getName().toLowerCase(Locale.ROOT);
        mime=name.endsWith(".webm")?"video/webm":name.endsWith(".mkv")?"video/x-matroska":"video/mp4";
        Priority[] priorities=new Priority[fs.numFiles()];
        Arrays.fill(priorities,Priority.IGNORE);priorities[index]=Priority.DEFAULT;
        handle.prioritizeFiles(priorities);
        handle.setFlags(TorrentFlags.SEQUENTIAL_DOWNLOAD);
        handle.resume();
        handle.setPieceDeadline((int)((offset+size-1)/piece),500);
        request((int)(offset/piece));
        ready=true;
    }
    synchronized void request(int first)throws IOException{
        if(stopped)throw new IOException();
        int end=(int)((offset+size-1)/piece);
        for(int i=first;i<=end&&i<first+6;i++)
            if(!handle.havePiece(i))handle.setPieceDeadline(i,(i-first)*300);
    }
    synchronized boolean availablePiece(int n)throws IOException{
        if(stopped)throw new IOException();
        return handle.havePiece(n);
    }
    InputStream stream(long start,long end)throws IOException{
        if(!ready||start<0||start>end||end>=size)throw new IOException();
        return new InputStream(){
            long pos=start;
            RandomAccessFile source;
            int last=-1;
            volatile boolean closed;
            public int read()throws IOException{
                byte[] b=new byte[1];return read(b,0,1)<0?-1:b[0]&255;
            }
            public int read(byte[] bytes,int off,int len)throws IOException{
                if(pos>end)return -1;
                if(len==0)return 0;
                int n=(int)((offset+pos)/piece);
                if(last!=n){
                    request(n);
                    int retries=0;
                    while(!closed&&(!availablePiece(n)||!file.isFile()||file.length()<=pos)){
                        if(++retries>900)throw new IOException();
                        try{Thread.sleep(100);}catch(InterruptedException e){throw new IOException(e);}
                    }
                    last=n;
                }
                if(closed||stopped)throw new IOException();
                if(source==null){source=new RandomAccessFile(file,"r");source.seek(pos);}
                int count=source.read(bytes,off,(int)Math.min(len,Math.min(end-pos+1,piece-(offset+pos)%piece)));
                if(count<1)throw new IOException();
                pos+=count;return count;
            }
            public void close()throws IOException{closed=true;if(source!=null)source.close();}
        };
    }
    synchronized void shutdown(){
        stopped=true;
        if(manager!=null)manager.stop();
        discard(dir);
    }
    static void discard(File folder){
        File[] files=folder.listFiles();
        if(files!=null)for(File f:files){
            if(java.nio.file.Files.isSymbolicLink(f.toPath()))f.delete();else discard(f);
        }
        folder.delete();
    }
}