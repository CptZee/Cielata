param([string]$Sdk = $env:ANDROID_HOME, [string]$Jdk = $env:JAVA_HOME)
$ErrorActionPreference = 'Stop'
if (!$Sdk -or !$Jdk) {throw 'Set ANDROID_HOME and JAVA_HOME or supply -Sdk and -Jdk.'}
$env:JAVA_HOME=$Jdk
$tools="$Sdk/build-tools/32.0.0"
$android="$Sdk/platforms/android-33/android.jar"
$root=(Resolve-Path "$PSScriptRoot/../..").Path
$out="$root/target/mobile"
$temp="$out/$([guid]::NewGuid())"
function Invoke-BuildTool($program) {
    & $program @args
    if ($LASTEXITCODE) { throw "$program failed" }
}
New-Item -ItemType Directory -Path "$temp/classes","$temp/res/drawable-nodpi","$temp/assets" -Force | Out-Null
Copy-Item "$root/assets/cielata.png" "$temp/res/drawable-nodpi"
$deps="$out/torrent"
New-Item -ItemType Directory -Force $deps | Out-Null
if(!(Test-Path "$deps/r8.jar")){
 Invoke-WebRequest -Uri 'https://dl.google.com/dl/android/maven2/com/android/tools/r8/8.3.37/r8-8.3.37.jar' -OutFile "$deps/r8.jar"
}
if((Get-FileHash "$deps/r8.jar").Hash -ne '59753E70A74F918389CC87F1B7D66B5C0862932559167425708DED159E3DE439'){throw 'Unexpected D8 checksum'}
$pins=@{
 'libtorrent4j'='F3CC58C318C7BCB680C9E20FD69695DD149602F33CCD953F932790DC771A4E35'
 'libtorrent4j-android-arm64'='59AA4C32C0DC62C95E24C2E3FDF805624625A1F8214E2442FAE492E381ECBBDC'
 'libtorrent4j-android-arm'='914157778F514661AABE4D3E72451C1D3004401CE6659407AB7CE94A3F273FBC'
 'libtorrent4j-android-x86_64'='07ED97A0CBFFBD8573A838E42549AA139B04D00AE2769EEEF1A6A5402ABA0CF3'
}
foreach($n in $pins.Keys){
 $file="$deps/$n.jar"
 if(!(Test-Path $file)){
   Invoke-WebRequest -Uri "https://repo.maven.apache.org/maven2/org/libtorrent4j/$n/2.1.0-39/$n-2.1.0-39.jar" -OutFile $file
 }
 if((Get-FileHash $file).Hash -ne $pins[$n]){throw "Unexpected library hash for $n"}
 if($n -ne 'libtorrent4j'){
   Push-Location $temp
   try{Invoke-BuildTool "$Jdk/bin/jar.exe" xf $file lib}finally{Pop-Location}
 }
}
Copy-Item "$root/assets/cielata.png" "$temp/assets"
Copy-Item "$root/PRIVACY.txt","$root/TERMS.txt","$root/COMMUNITY.txt" "$temp/assets"
Copy-Item "$root/mobile/web/*" "$temp/assets"
Invoke-BuildTool "$Jdk/bin/javac.exe" -cp "$deps/libtorrent4j.jar" -encoding UTF-8 -source 8 -target 8 -bootclasspath "$android;$tools/core-lambda-stubs.jar" -d "$temp/classes" "$PSScriptRoot/MainActivity.java" "$PSScriptRoot/Providers.java" "$PSScriptRoot/Endpoint.java" "$PSScriptRoot/Account.java" "$PSScriptRoot/Swarm.java" "$PSScriptRoot/Torrents.java"
Invoke-BuildTool "$Jdk/bin/jar.exe" cf "$temp/code.jar" -C "$temp/classes" .
Invoke-BuildTool "$Jdk/bin/java.exe" -cp "$deps/r8.jar" com.android.tools.r8.D8 --min-api 26 --lib $android --output "$temp" "$temp/code.jar" "$deps/libtorrent4j.jar"
Invoke-BuildTool "$tools/aapt.exe" package -f -M "$PSScriptRoot/AndroidManifest.xml" -S "$temp/res" -A "$temp/assets" -I $android -F "$temp/app.apk"
Push-Location $temp
try {Invoke-BuildTool "$tools/aapt.exe" add app.apk classes.dex lib/arm64-v8a/libtorrent4j.so lib/armeabi-v7a/libtorrent4j.so lib/x86_64/libtorrent4j.so} finally {Pop-Location}
Invoke-BuildTool "$tools/zipalign.exe" -f 4 "$temp/app.apk" "$temp/aligned.apk"
$key="$out/debug.jks"
if (!(Test-Path $key)) {
    Invoke-BuildTool "$Jdk/bin/keytool.exe" -genkeypair -alias mobile -keystore $key -storepass android -keypass android -keyalg RSA -validity 3650 -dname "CN=Cielata Development"
}
$apk="$out/Cielata-Android-test.apk"
Invoke-BuildTool "$Jdk/bin/java.exe" -jar "$tools/lib/apksigner.jar" sign --ks $key --ks-pass pass:android --out $apk "$temp/aligned.apk"
Invoke-BuildTool "$Jdk/bin/java.exe" -jar "$tools/lib/apksigner.jar" verify --verbose $apk
Write-Output $apk