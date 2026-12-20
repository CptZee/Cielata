package app.cielata.mobile;
import java.net.InetAddress;
import java.io.IOException;
class EndpointTest {
    public static void main(String[] args) throws Exception {
        Endpoint.parse("https://provider.example/config/manifest.json",false);
        Endpoint.parse("https://provider.example/stream/series/tt1:1:1.json",false);
        Endpoint.parse("https://video.example/sample.mp4?key=sample",true);
        for(String url:new String[]{"http://provider.example/manifest.json","https://user@provider.example/manifest.json",
                "https://localhost/manifest.json","https://provider.example:8443/manifest.json",
                "https://127.0.0.1/manifest.json","https://example.local/manifest.json","https://provider.example/bad"}){
            try {Endpoint.parse(url,false);throw new AssertionError(url);}catch(IOException expected){}
        }
        for(String address:new String[]{"127.0.0.1","192.168.0.1","169.254.1.1","172.20.1.1","10.1.1.1","::1","fc00::1"}){
            try{Endpoint.check(InetAddress.getByName(address));throw new AssertionError(address);}catch(IOException expected){}
        }
        System.out.println("Endpoint validation passed");
    }
}
