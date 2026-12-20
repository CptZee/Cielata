package app.cielata.mobile;
import java.net.*;
import java.io.IOException;
import java.util.Locale;

final class Endpoint {
    static URL parse(String raw, boolean media) throws Exception {
        URI uri=new URI(raw);
        String host=uri.getHost();
        if(raw.length()>8192 || !"https".equals(uri.getScheme()) || host==null ||
           !host.matches("[a-zA-Z0-9.-]+[.][a-zA-Z]{2,}") ||
           host.toLowerCase(Locale.ROOT).endsWith(".local") ||
           uri.getRawUserInfo()!=null || uri.getFragment()!=null ||
           (uri.getPort()!=443 && uri.getPort()!=-1))throw new IOException();
        if(!media && !(uri.getPath().endsWith("/manifest.json") ||
            uri.getPath().matches(".*/(stream|subtitles)/(series|movie)/tt[0-9]+(:[0-9]+:[0-9]+)?[.]json")))throw new IOException();
        return uri.toURL();
    }
    static void check(InetAddress ip)throws IOException{
        byte[] a=ip.getAddress();
        if(ip.isAnyLocalAddress()||ip.isSiteLocalAddress()||ip.isLinkLocalAddress()||
           ip.isLoopbackAddress()||ip.isMulticastAddress()||
           (a.length==16 && (a[0]&254)==252) ||
           (a.length==4 && (a[0]==0 || (a[0]==100 && (a[1]&192)==64))))throw new IOException();
    }
}