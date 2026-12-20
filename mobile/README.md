# Cielata Android 0.4.2 test build

## Source filtering
Open Sources and tap an installed provider to load its results. More → Change source opens the same controls in the player. Filter by quality, type, provider, codec, language, minimum seeders, maximum size, HDR and exclusions. Settings → Data saver hides 4K and 1080p independently of Clear filters. Results stay in provider order and load 20 at a time after filtering. Smart Play chooses among loaded playable matches. Prioritize reliable torrents is optional. Popular marks the provider's highest reported seeder count of at least ten. Last used is saved as a fingerprint per title or episode after playback starts. Private sessions skip filter and source history writes. Clear history removes those fingerprints.

External HTTPS offers open with confirmation outside the app. HTTPS .torrent links require host approval and a separate torrent session prompt.

## Peer playback

Use Files in the player to browse a multi-video torrent. Common S01E02 and 1x02 names are grouped by season. Switching stops the current session and prompts again. The picker is disabled during watch parties. Buffer statistics optionally includes peer count and upload/download rates. New Library torrent history entries keep a local info hash and file index for resume, excluding tracker URLs. They are excluded from account sync. Private sessions skip history updates. Clear watch history to remove saved progress.
Open Library and paste a public BitTorrent v1 magnet or hex info hash, or choose a .torrent file up to 2 MB. Enabled stream add-ons can also provide infoHash, fileIdx or magnet results. Allow each session separately. Only use media you have permission to distribute. Your IP address and torrent identifier are visible to other participants. Playback uploads pieces, including while paused, and can download the full selected file. Close or stop the player to end sharing. Temporary files are cleared on shutdown or next launch after a crash.

Discovery uses DHT, ignoring embedded trackers and web seeds. Files are used for their v1 info hash only. Private torrents, tracker-only swarms and v2-only links are unsupported. MP4, M4V, WebM and MKV depend on WebView codecs. Multi-file results show up to 500 choices. One session at a time, no kids profiles. The build pins libtorrent4j 2.1.0-39 and D8 8.3.37. Initial builds require access to Maven Central and Google's Android Maven repository.

Downloaded episodes offer Play next in More and at the end of playback. Only the immediately following episode in the same season qualifies. Adults can enable an eight-second autoplay countdown under Settings or More. Kids always choose manually from shared downloads. Watch parties skip this feature.

The Android app bundles a touch interface in Android System WebView. Native components handle the document picker, app-private downloads, Android Keystore, picture-in-picture and access to Cielata's existing API. The Android APK is a development build. iOS cloud builds are paused.

## Test on a phone

1. Use Android 8 or newer with a current Android System WebView. Install the test APK from target/mobile. Updates require the same test key. Export local data before replacing a build signed with another key. Uninstalling removes local data.
2. Use **Library → Open video from device** to test a local MP4. Drag the timeline to preview local videos or downloads and release to seek. Streams show the target time only. Try seeking, subtitles, bookmarks, dialogue boost and the equalizer under **More**. Reopen the same file to test resume. Enable **Keep playing while browsing** and tap Back. Use PiP during active playback to test Android picture-in-picture.
3. Enable Cinemeta for movie and series discovery. Open a series, choose a season and mark an episode watched. Open a local file from the episode to associate progress with it. Current release dates come from the loaded catalog.
4. Under Settings, install a trusted HTTPS manifest ending in /manifest.json. The configuration is protected with a device key. Tap Sources on a movie or episode, choose a provider, and approve each host before using it. Try refusing a host first. Profile switching or restarting clears approvals. Providers and media hosts receive network requests. Use only sources you have permission to access.
5. Direct HTTPS MP4 and WebM files depend on Android codec support. Redirects, custom headers, and playlist streams are unsupported. Seekable streams need byte ranges. Downloads need a known content length and supported video MIME type. Keep the app open until complete. Find completed files in Library. Open an SRT or VTT file or select a subtitle provider under More.
6. Use the avatar to add or switch profiles. Local profiles separate preferences and history. Set a 4–8 digit PIN in Settings under Household. PINs control profile switching and cannot be recovered. They do not encrypt files. Add adult viewers and set all adult PINs before adding kids. Approve titles on their details page and share individual downloads in Library. Kids can only play shared downloads. Private sessions pause history and recent searches. They do not hide your network activity.
7. Accounts are optional. Sign-in uses the live Cielata service. Test with a dedicated account. The manual merge in Settings exchanges library metadata and playback progress with this account. Saved and watched sets are combined. Progress uses the latest timestamp. Local files, bookmarks and provider configurations stay on the phone.
8. Use Party for online invites or start a party from a title. Everyone brings their own source. Test host and guest synchronization with separate accounts. Use Explore for news, discussions, shared picks and messaging. News is an optional setting.

## Build and regression

From the Cielata root with JDK 11, SDK platform 33 and Build Tools 32.0.0 installed, run

    ./mobile/android/build.ps1 -Sdk D:/Android/SDK -Jdk D:/Android/OpenJDK

The output is target/mobile/Cielata-Android-test.apk. Keep target/mobile/debug.jks local. The test key has a public development password and must never be used for store distribution.

For regression testing, install FFmpeg and make Playwright with Chromium available to Node, then run

    ./mobile/android/verify.ps1 -Sdk D:/Android/SDK -Jdk D:/Android/OpenJDK

The suite checks APK assets and signatures, Java endpoint validation, layout, catalog navigation, playback, profiles and simulated bridges. It does not exercise Android lifecycle behavior, real credentials, live watch parties or real third-party media servers.

## Remaining Windows differences

No casting, desktop integrations, LAN parties, automatic background cloud sync, subtitle translation, adaptive quality switching, scheduled release alerts or persistent background download worker. The app uses a lightweight title forum and a catalog release list. The browser player exposes audio languages only when supported by the WebView. Profile data export is JSON. Local clearing preserves downloaded videos and the profile name. Cloud account deletion is separate and requires contacting support in this preview.

## iOS source

On macOS with Xcode and XcodeGen, run xcodegen generate in mobile/ios and open Cielata.xcodeproj. Native Android bridge features need iOS implementations. The private iOS repository still holds the earlier preview. It has not been updated or built by the Android work.
