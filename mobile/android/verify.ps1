param([string]$Sdk=$env:ANDROID_HOME,[string]$Jdk=$env:JAVA_HOME)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/../..").Path
Push-Location $root
try {
    & "$PSScriptRoot/build.ps1" -Sdk $Sdk -Jdk $Jdk
    $apk="$root/target/mobile/Cielata-Android-test.apk"
    $files=& "$Sdk/build-tools/32.0.0/aapt.exe" list $apk
    if($LASTEXITCODE -or ($files -match '(\.jks|\.pem|\.p12|\.keystore|\.env)$')){throw 'APK packaging failed'}
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip=[IO.Compression.ZipFile]::OpenRead($apk)
    try {
        foreach($asset in (Get-ChildItem mobile/web -File)){
            $entry=$zip.GetEntry("assets/$($asset.Name)")
            if(!$entry){throw "Missing $asset"}
            $stream=$entry.Open()
            try{
                if((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash $asset.FullName).Hash){throw "Stale $asset"}
            }finally{$stream.Dispose()}
        }
        foreach($f in @('assets/TORRENT.txt','assets/cielata.png','assets/TERMS.txt','assets/PRIVACY.txt','assets/COMMUNITY.txt','classes.dex','lib/arm64-v8a/libtorrent4j.so','lib/armeabi-v7a/libtorrent4j.so','lib/x86_64/libtorrent4j.so')){
            if(!$zip.GetEntry($f)){throw "Missing $f"}
        }
    }finally{$zip.Dispose()}
    & "$Jdk/bin/javac.exe" -d target/mobile mobile/android/Endpoint.java mobile/EndpointTest.java
    if($LASTEXITCODE){throw 'Validation test failed to compile'}
    & "$Jdk/bin/java.exe" -cp target/mobile app.cielata.mobile.EndpointTest
    if($LASTEXITCODE){throw 'Endpoint test failed'}
    if($env:OS -eq 'Windows_NT' -and [Environment]::Is64BitOperatingSystem){
        $lib=(Resolve-Path target/mobile/torrent).Path
        $dll="$lib/lib/x86_64/libtorrent4j.dll"
        if(!(Test-Path "$lib/libtorrent4j-windows.jar")){
            Invoke-WebRequest -Uri 'https://repo.maven.apache.org/maven2/org/libtorrent4j/libtorrent4j-windows/2.1.0-39/libtorrent4j-windows-2.1.0-39.jar' -OutFile "$lib/libtorrent4j-windows.jar"
        }
        if((Get-FileHash "$lib/libtorrent4j-windows.jar").Hash -ne '98B94BAA899C0A92019BF61F360D1D4FFD9DA4F3BC7F6C1076FA8E639A96346E'){throw 'Invalid test engine checksum'}
        Push-Location $lib
        try{& "$Jdk/bin/jar.exe" xf libtorrent4j-windows.jar lib/x86_64/libtorrent4j.dll}finally{Pop-Location}
        if((Get-FileHash $dll).Hash -ne 'ED171E8F9DA4C654055686AD6AA3CEF9F053C04D860239DB30E98709567778AF'){throw 'Invalid native test library'}
        & "$Jdk/bin/javac.exe" -cp "$lib/libtorrent4j.jar" -d target/mobile mobile/android/Swarm.java mobile/SwarmTest.java
        if($LASTEXITCODE){throw 'Torrent fixture compilation failed'}
        & "$Jdk/bin/java.exe" "-Dlibtorrent4j.jni.path=$dll" -cp "$lib/libtorrent4j.jar;target/mobile" app.cielata.mobile.SwarmTest
        if($LASTEXITCODE){throw 'Torrent peer test failed'}
    }
    & ffmpeg.exe -loglevel error -y -f lavfi -i testsrc2=size=320x180:rate=12 -t 40 -c:v libvpx -deadline realtime -an target/mobile/fixture.webm
    if($LASTEXITCODE){throw 'Video fixture failed'}
    foreach($test in @('test','playback-test','provider-test','account-test','family-test')){
        & node "mobile/$test.cjs"
        if($LASTEXITCODE){throw "Failed $test"}
    }
    $hash=(Get-FileHash $apk -Algorithm SHA256).Hash
    "$hash  Cielata-Android-test.apk" | Set-Content target/mobile/SHA256SUMS.txt -Encoding ascii
    Write-Output $hash
}finally{Pop-Location}
