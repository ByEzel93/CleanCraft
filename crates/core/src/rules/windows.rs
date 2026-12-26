//! What can go on Windows. Everything here lies in the person's own `AppData`; what belongs to Windows itself waits
//! until CleanCraft can ask for an administrator.
//!
//! Left out on purpose, because people lose something with it: music that Spotify keeps for the way, effects that CapCut
//! fetched, recordings and replays of games, attachments that Outlook still sends, chats in Zoom's folder, the list of
//! recently opened files, and packages that Yarn's projects run from.
use super::Category::{AiTools, AppCaches, DevTools, DiskImages, Logs, MailDownloads, OldBackups, OldVersions, Temporary, Trash};
use super::Pick::{Binned, Children, Chromium, Except, Named, NpxTools, OutrunApps, Setups, Superseded, Untouched};
use super::Safety::{Review, Safe};
use super::{EDITOR_CACHES, EDITOR_REST, GECKO_CACHES, Rule, rule};

pub(super) const WINDOWS: &[Rule] = &[
    rule(DevTools, "AppData/Local/npm-cache/_cacache", Children, Safe).of("node").named("npm"),
    rule(DevTools, "AppData/Local/npm-cache/_npx", NpxTools, Review).of("node").named("npx"),
    rule(DevTools, "AppData/Local/npm-cache", Named(&["_logs"]), Safe).of("node").named("npm"),
    rule(DevTools, "AppData/Local/Yarn/Cache", Children, Safe).of("node").named("Yarn"),
    rule(DevTools, "AppData/Local/pnpm-cache", Children, Safe).of("node").named("pnpm"),
    rule(DevTools, "AppData/Local/pnpm/store", Children, Review).of("node").named("pnpm"),
    rule(DevTools, "AppData/Local/node-gyp", Named(&["Cache"]), Safe).of("node").named("node-gyp"),
    rule(DevTools, "AppData/Local/node/corepack", Children, Review).of("node").named("Node"),
    rule(DevTools, "AppData/Local/electron", Named(&["Cache"]), Safe).of("node").named("Electron"),
    rule(DevTools, "AppData/Local/electron-builder", Named(&["Cache"]), Safe).of("node").named("Electron"),
    rule(DevTools, "AppData/Local/pip", Named(&["cache"]), Safe).of("pip").named("pip"),
    rule(DevTools, "AppData/Local/pypoetry/Cache", Named(&["cache", "artifacts"]), Safe).of("poetry").named("Poetry"),
    rule(DevTools, "AppData/Local/pypoetry/Cache", Children, Review).of("poetry").named("Poetry"),
    rule(DevTools, "AppData/Local/pdm/pdm/Cache", Children, Review).of("pdm").named("PDM"),
    rule(DevTools, "AppData/Local/uv", Named(&["cache"]), Review).of("uv").named("uv"),
    rule(DevTools, "AppData/Local/go-build", Children, Safe).of("go").named("Go"),
    rule(DevTools, "AppData/Local/NuGet", Named(&["v3-cache", "http-cache", "plugins-cache"]), Safe).of("dotnet").named("NuGet"),
    rule(DevTools, "AppData/Local/Composer", Children, Review).of("php").named("Composer"),
    rule(DevTools, "AppData/Local/Coursier/cache", Children, Review).named("Coursier"),
    // Its folder also holds what programs saved.
    rule(DevTools, "AppData/Local/deno", Named(&["deps", "gen", "npm", "remote"]), Review).of("deno").named("Deno"),
    rule(DevTools, "AppData/Local/Microsoft/TypeScript", Children, Review).of("code").named("TypeScript"),
    rule(DevTools, "AppData/Local/ms-playwright", Children, Review).named("Playwright"),
    rule(DevTools, "AppData/Local/Cypress", Named(&["Cache"]), Review).of("cypress").named("Cypress"),
    // Windows doesn't tell which files an editor has open, so none of them may run.
    rule(DevTools, "AppData/Local/JetBrains/*", EDITOR_CACHES, Safe).of("jetbrains"),
    rule(DevTools, "AppData/Local/JetBrains/*", EDITOR_REST, Review).of("jetbrains"),
    rule(DevTools, "AppData/Local/Google/AndroidStudio*", EDITOR_CACHES, Safe).of("studio64"),
    rule(DevTools, "AppData/Local/Google/AndroidStudio*", EDITOR_REST, Review).of("studio64"),
    rule(DevTools, "AppData/Roaming/Code", Named(&["CachedData", "CachedExtensionVSIXs"]), Review).of("code").named("VS Code"),
    rule(DevTools, "AppData/Roaming/Cursor", Named(&["CachedData", "CachedExtensionVSIXs"]), Review).of("cursor").named("Cursor"),
    rule(DevTools, "AppData/Local/Microsoft/VisualStudio/*", Named(&["ComponentModelCache", "ImageCache"]), Review).of("devenv").named("Visual Studio"),
    rule(AiTools, "AppData/Roaming/Claude/claude-code", Superseded, Review).named("Claude"),
    rule(AiTools, "AppData/Roaming/Claude/claude-code-vm", Superseded, Review).named("Claude"),
    // Attachments that somebody opened in a mail. Outlook makes a folder with a name of its own for them.
    rule(MailDownloads, "AppData/Local/Microsoft/Windows/INetCache/Content.Outlook/*", Children, Review).of("outlook").named("Outlook"),
    rule(DiskImages, "", Setups, Review).in_downloads(),
    rule(DiskImages, "", Setups, Review).on_desktop(),
    rule(OldVersions, "AppData/Roaming/JetBrains", Superseded, Review).named("JetBrains"),
    // The app's own updater clears them the time after the next.
    rule(OldVersions, "AppData/Local/*", OutrunApps, Review),
    rule(OldBackups, "AppData/Roaming/Apple Computer/MobileSync/Backup", super::Pick::OldBackups, Review),
    rule(OldBackups, "Apple/MobileSync/Backup", super::Pick::OldBackups, Review),
    rule(Temporary, "AppData/Local/Temp", Untouched, Safe),
    rule(Temporary, "AppData/Local/SquirrelTemp", Untouched, Safe),
    rule(Temporary, "AppData/Local/Packages/*/TempState", Untouched, Safe),
    // Updates that apps fetched and then installed.
    rule(Temporary, "AppData/Local/*-updater", Untouched, Safe),
    rule(Logs, "AppData/Local/CrashDumps", Untouched, Safe).named("Windows"),
    rule(Logs, "AppData/Local/Microsoft/Windows/WER/ReportArchive", Untouched, Safe).named("Windows"),
    rule(Logs, "AppData/Local/Microsoft/Windows/WER/ReportQueue", Untouched, Safe).named("Windows"),
    // Only of apps that are known to keep nothing else there: others call the chats of a person logs.
    rule(Logs, "AppData/Roaming/Code/logs", Untouched, Safe).of("code").named("VS Code"),
    rule(Logs, "AppData/Roaming/Cursor/logs", Untouched, Safe).of("cursor").named("Cursor"),
    rule(Logs, "AppData/Roaming/discord/logs", Untouched, Safe).of("discord").named("Discord"),
    rule(Logs, "AppData/Roaming/Slack/logs", Untouched, Safe).of("slack").named("Slack"),
    rule(Logs, "AppData/Roaming/GitHub Desktop/logs", Untouched, Safe).of("githubdesktop").named("GitHub Desktop"),
    rule(Logs, "AppData/Local/Docker/log", Untouched, Safe).of("docker desktop").named("Docker"),
    rule(Logs, "AppData/Local/Microsoft/OneDrive/logs", Untouched, Safe).of("onedrive").named("OneDrive"),
    // Browsers. Each profile has caches of its own.
    rule(AppCaches, "AppData/Local/Google/Chrome/User Data/*", Chromium, Safe).of("chrome").named("Google Chrome"),
    rule(AppCaches, "AppData/Local/Google/Chrome Beta/User Data/*", Chromium, Safe).of("chrome").named("Google Chrome Beta"),
    rule(AppCaches, "AppData/Local/Google/Chrome SxS/User Data/*", Chromium, Safe).of("chrome").named("Google Chrome Canary"),
    rule(AppCaches, "AppData/Local/Chromium/User Data/*", Chromium, Safe).of("chrome").named("Chromium"),
    rule(AppCaches, "AppData/Local/Microsoft/Edge/User Data/*", Chromium, Safe).of("msedge").named("Microsoft Edge"),
    rule(AppCaches, "AppData/Local/Microsoft/Edge Beta/User Data/*", Chromium, Safe).of("msedge").named("Microsoft Edge Beta"),
    rule(AppCaches, "AppData/Local/Microsoft/Edge Dev/User Data/*", Chromium, Safe).of("msedge").named("Microsoft Edge Dev"),
    rule(AppCaches, "AppData/Local/BraveSoftware/Brave-Browser/User Data/*", Chromium, Safe).of("brave").named("Brave"),
    rule(AppCaches, "AppData/Local/Vivaldi/User Data/*", Chromium, Safe).of("vivaldi").named("Vivaldi"),
    rule(AppCaches, "AppData/Local/Yandex/YandexBrowser/User Data/*", Chromium, Safe).of("browser").named("Yandex Browser"),
    rule(AppCaches, "AppData/Local/Opera Software/*", Chromium, Safe).of("opera").named("Opera"),
    rule(AppCaches, "AppData/Local/Opera Software/*/Default", Chromium, Safe).of("opera").named("Opera"),
    rule(AppCaches, "AppData/Roaming/Opera Software/*", Chromium, Safe).of("opera").named("Opera"),
    rule(AppCaches, "AppData/Roaming/Opera Software/*/Default", Chromium, Safe).of("opera").named("Opera"),
    rule(AppCaches, "AppData/Local/Mozilla/Firefox/Profiles/*", GECKO_CACHES, Safe).of("firefox").named("Firefox"),
    rule(AppCaches, "AppData/Local/Thunderbird/Profiles/*", GECKO_CACHES, Safe).of("thunderbird").named("Thunderbird"),
    // Pages that Windows and older apps fetched. Next to them lies what Outlook opened.
    rule(AppCaches, "AppData/Local/Microsoft/Windows/INetCache", Named(&["IE", "Low"]), Safe).named("Windows"),
    rule(AppCaches, "AppData/Local/Packages/*/AC/INetCache", Children, Safe),
    // Teams keeps more than caches in its folders.
    rule(AppCaches, "AppData/Roaming/Microsoft/Teams", Chromium, Safe).of("teams").named("Microsoft Teams"),
    rule(AppCaches, "AppData/Local/Packages/MSTeams_8wekyb3d8bbwe/LocalCache/Microsoft/MSTeams/EBWebView/*", Chromium, Safe)
        .of("ms-teams")
        .named("Microsoft Teams"),
    rule(AppCaches, "AppData/Local/Steam/htmlcache", Chromium, Safe).of("steam").named("Steam"),
    rule(AppCaches, "AppData/Local/Steam/htmlcache/Default", Chromium, Safe).of("steam").named("Steam"),
    rule(AppCaches, "AppData/Local/EpicGamesLauncher/Saved/webcache*", Chromium, Safe).of("epicgameslauncher").named("Epic Games"),
    rule(AppCaches, "AppData/Local/Battle.net/BrowserCaches/*", Chromium, Safe).of("battle.net").named("Battle.net"),
    // Without them every game prepares its pictures anew when it is started next.
    rule(AppCaches, "AppData/Local/NVIDIA", Named(&["DXCache", "GLCache"]), Review).named("NVIDIA"),
    rule(AppCaches, "AppData/Local/NVIDIA Corporation", Named(&["NV_Cache"]), Review).named("NVIDIA"),
    rule(AppCaches, "AppData/Local/AMD", Named(&["DxCache", "DXCache", "DxcCache", "GLCache", "VkCache"]), Review).named("AMD"),
    rule(AppCaches, "AppData/LocalLow/Intel", Named(&["ShaderCache"]), Review).named("Intel"),
    rule(AppCaches, "AppData/Local/D3DSCache", Children, Review).named("DirectX"),
    rule(AppCaches, "AppData/Roaming/Adobe/Common", Named(&["Media Cache", "Media Cache Files"]), Review).named("Adobe"),
    // `vfs` holds what is still to be sent to a cloud.
    rule(AppCaches, "AppData/Local/rclone", Except(&["vfs", "vfsMeta"]), Review).of("rclone").named("rclone"),
    // All other apps that are built on Chromium, and those that show pages with the help of Edge.
    rule(AppCaches, "AppData/Roaming/*", Chromium, Safe),
    rule(AppCaches, "AppData/Local/*", Chromium, Safe),
    rule(AppCaches, "AppData/Local/*/EBWebView/Default", Chromium, Safe),
    rule(Trash, "", Binned, Safe).in_bins(),
];
