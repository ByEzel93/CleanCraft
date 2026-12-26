//! What can go on Linux. All of it lies in the person's own home folder. Packages belong to the system's own tools, and
//! what is in `/tmp` and `/var` is cleared by the system itself.
use super::Category::{AiTools, AppCaches, DevTools, DiskImages, Logs, OldVersions, Trash};
use super::Pick::{self, Children, Chromium, Except, Files, Named, OldVersions as Outdated, Superseded, Untouched};
use super::Safety::{Review, Safe};
use super::{EDITOR_CACHES, EDITOR_REST, GECKO_CACHES, Rule, rule};

/// Folders among the caches that hold more than copies: signs that somebody is signed in, models and chats, music for the
/// way, files that wait to be sent or were just received, what was typed before, and words that a keyboard learned.
const OTHERS: Pick = Except(&[
    "huggingface",
    "lm-studio",
    "spotify",
    "kioexec",
    "gvfs",
    "gvfsd",
    "obexd",
    "evolution",
    "rclone",
    "lutris",
    "winetricks",
    "gnupg",
    "dconf",
    "doc",
    "ibus",
    "tracker3",
    "zsh",
    "bash",
    "fish",
    "oh-my-zsh",
    "vim",
    "nvim",
    "emacs",
    "tmp",
]);

pub(super) const LINUX: &[Rule] = &[
    rule(DevTools, ".cache/pip", Children, Safe).of("pip").named("pip"),
    rule(DevTools, ".cache/yarn", Children, Safe).of("node").named("Yarn"),
    rule(DevTools, ".cache/pnpm", Children, Safe).of("node").named("pnpm"),
    rule(DevTools, ".local/share/pnpm/store", Children, Review).of("node").named("pnpm"),
    rule(DevTools, ".cache", Named(&["node-gyp", "electron", "electron-builder"]), Safe).of("node"),
    rule(DevTools, ".cache/go-build", Children, Safe).of("go").named("Go"),
    rule(DevTools, ".cache/pypoetry", Named(&["cache", "artifacts"]), Safe).of("poetry").named("Poetry"),
    rule(DevTools, ".cache/pypoetry", Children, Review).of("poetry").named("Poetry"),
    // Its folder also holds what programs saved.
    rule(DevTools, ".cache/deno", Named(&["deps", "gen", "npm", "remote"]), Review).of("deno").named("Deno"),
    rule(DevTools, ".cache/ms-playwright", Children, Review).named("Playwright"),
    rule(DevTools, ".cache/Cypress", Children, Review).of("Cypress").named("Cypress"),
    rule(DevTools, ".local/share/NuGet", Named(&["v3-cache", "http-cache", "plugins-cache"]), Safe).of("dotnet").named("NuGet"),
    rule(DevTools, ".cache/JetBrains/*", EDITOR_CACHES, Safe).as_one(),
    rule(DevTools, ".cache/JetBrains/*", EDITOR_REST, Review).as_one(),
    rule(DevTools, ".cache/Google/AndroidStudio*", EDITOR_CACHES, Safe).as_one(),
    rule(DevTools, ".cache/Google/AndroidStudio*", EDITOR_REST, Review).as_one(),
    // The same editors from Flatpak and Snap.
    rule(DevTools, ".var/app/*/cache/JetBrains/*", EDITOR_CACHES, Safe).as_one(),
    rule(DevTools, ".var/app/*/cache/JetBrains/*", EDITOR_REST, Review).as_one(),
    rule(DevTools, ".var/app/*/cache/Google/AndroidStudio*", EDITOR_CACHES, Safe).as_one(),
    rule(DevTools, ".var/app/*/cache/Google/AndroidStudio*", EDITOR_REST, Review).as_one(),
    rule(DevTools, "snap/*/common/.cache/JetBrains/*", EDITOR_CACHES, Safe).as_one(),
    rule(DevTools, "snap/*/common/.cache/JetBrains/*", EDITOR_REST, Review).as_one(),
    rule(DevTools, "snap/*/common/.cache/Google/AndroidStudio*", EDITOR_CACHES, Safe).as_one(),
    rule(DevTools, "snap/*/common/.cache/Google/AndroidStudio*", EDITOR_REST, Review).as_one(),
    rule(DevTools, ".config/Code", Named(&["CachedData", "CachedExtensionVSIXs"]), Review).of("code").named("VS Code"),
    rule(DevTools, ".config/Cursor", Named(&["CachedData", "CachedExtensionVSIXs"]), Review).of("cursor").named("Cursor"),
    rule(DevTools, ".cache", Named(&["ccache", "sccache", "bazel", "bazelisk", "pdm", "composer", "coursier", "typescript", "helm"]), Review),
    rule(DevTools, ".ccache", Children, Review).named("ccache"),
    // What the cluster can do and its answers. How to sign in may lie next to them.
    rule(DevTools, ".kube/cache", Named(&["discovery", "http"]), Safe).of("kubectl").named("Kubernetes"),
    rule(AiTools, ".local/share/claude/versions", Outdated(".local/bin/claude"), Safe).named("Claude Code"),
    // No AppImage: people run their apps from there.
    rule(DiskImages, "", Files(&["deb", "rpm", "flatpakref", "iso"]), Review).in_downloads(),
    rule(DiskImages, "", Files(&["deb", "rpm", "flatpakref", "iso"]), Review).on_desktop(),
    rule(OldVersions, ".config/JetBrains", Superseded, Review).named("JetBrains"),
    // Only of apps that are known to keep nothing else there: others call the chats of a person logs.
    rule(Logs, ".config/Code/logs", Untouched, Safe).named("VS Code"),
    rule(Logs, ".config/Cursor/logs", Untouched, Safe).named("Cursor"),
    rule(Logs, ".config/Slack/logs", Untouched, Safe).named("Slack"),
    rule(Logs, ".config/discord/logs", Untouched, Safe).named("Discord"),
    rule(Logs, ".local/share/Steam/logs", Untouched, Safe).named("Steam"),
    rule(Logs, ".local/share/xorg", Files(&["old"]), Safe).named("Xorg"),
    // Browsers. Each profile has caches of its own.
    rule(AppCaches, ".cache/google-chrome*/*", Chromium, Safe).of("chrome").named("Google Chrome"),
    rule(AppCaches, ".cache/chromium/*", Chromium, Safe).of("chromium").named("Chromium"),
    rule(AppCaches, ".cache/microsoft-edge*/*", Chromium, Safe).of("msedge").named("Microsoft Edge"),
    rule(AppCaches, ".cache/BraveSoftware/Brave-Browser/*", Chromium, Safe).of("brave").named("Brave"),
    rule(AppCaches, ".cache/vivaldi*/*", Chromium, Safe).of("vivaldi-bin").named("Vivaldi"),
    rule(AppCaches, ".cache/yandex-browser*/*", Chromium, Safe).of("yandex_browser").named("Yandex Browser"),
    rule(AppCaches, ".cache/opera*", Chromium, Safe).of("opera").named("Opera"),
    rule(AppCaches, ".cache/opera*/Default", Chromium, Safe).of("opera").named("Opera"),
    rule(AppCaches, ".cache/mozilla/firefox/*", GECKO_CACHES, Safe).of("firefox").named("Firefox"),
    rule(AppCaches, ".cache/librewolf/*", GECKO_CACHES, Safe).of("librewolf").named("LibreWolf"),
    rule(AppCaches, ".cache/waterfox/*", GECKO_CACHES, Safe).of("waterfox").named("Waterfox"),
    rule(AppCaches, ".cache/zen/*", GECKO_CACHES, Safe).of("zen").named("Zen"),
    rule(AppCaches, ".cache/thunderbird/*", GECKO_CACHES, Safe).of("thunderbird").named("Thunderbird"),
    // The same as Flatpak and Snap keep them.
    rule(AppCaches, ".var/app/*/cache/google-chrome/*", Chromium, Safe).named("Google Chrome"),
    rule(AppCaches, ".var/app/*/cache/chromium/*", Chromium, Safe).named("Chromium"),
    rule(AppCaches, ".var/app/*/cache/microsoft-edge/*", Chromium, Safe).named("Microsoft Edge"),
    rule(AppCaches, ".var/app/*/cache/BraveSoftware/Brave-Browser/*", Chromium, Safe).named("Brave"),
    rule(AppCaches, ".var/app/*/cache/mozilla/firefox/*", GECKO_CACHES, Safe).of("firefox").named("Firefox"),
    rule(AppCaches, ".var/app/*/cache/thunderbird/*", GECKO_CACHES, Safe).of("thunderbird").named("Thunderbird"),
    rule(AppCaches, "snap/*/common/.cache/mozilla/firefox/*", GECKO_CACHES, Safe).of("firefox").named("Firefox"),
    rule(AppCaches, "snap/*/common/.cache/thunderbird/*", GECKO_CACHES, Safe).of("thunderbird").named("Thunderbird"),
    rule(AppCaches, "snap/*/common/.cache/chromium/*", Chromium, Safe).named("Chromium"),
    rule(AppCaches, "snap/*/common/.cache/BraveSoftware/Brave-Browser/*", Chromium, Safe).named("Brave"),
    // Small versions of pictures, and lists that the desktop makes again.
    rule(AppCaches, ".cache", Named(&["thumbnails", "fontconfig", "gstreamer-1.0"]), Safe),
    rule(AppCaches, ".local/share/Steam/appcache/httpcache", Children, Safe).of("steam").named("Steam"),
    rule(AppCaches, ".local/share/Steam/config/htmlcache", Chromium, Safe).of("steam").named("Steam"),
    rule(AppCaches, ".local/share/Steam/config/htmlcache/Default", Chromium, Safe).of("steam").named("Steam"),
    // Without them every game prepares its pictures anew when it is started next.
    rule(AppCaches, ".local/share/Steam/steamapps/shadercache", Children, Review).of("steam").named("Steam"),
    rule(AppCaches, ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/shadercache", Children, Review).of("steam").named("Steam"),
    rule(AppCaches, ".nv", Named(&["GLCache"]), Review).named("NVIDIA"),
    // `vfs` holds what is still to be sent to a cloud.
    rule(AppCaches, ".cache/rclone", Except(&["vfs", "vfsMeta"]), Review).of("rclone").named("rclone"),
    // All other apps that are built on Chromium.
    rule(AppCaches, ".config/*", Chromium, Safe),
    rule(AppCaches, ".cache/*", Chromium, Safe),
    rule(AppCaches, ".var/app/*/config/*", Chromium, Safe),
    // Nobody knows what each app calls a cache, so a person decides about the rest.
    rule(AppCaches, ".cache", OTHERS, Review),
    rule(AppCaches, ".var/app/*/cache", OTHERS, Review),
    rule(AppCaches, "snap/*/common/.cache", OTHERS, Review),
    rule(Trash, ".local/share/Trash/files", Children, Safe),
    // Those of other disks.
    rule(Trash, "", Children, Safe).in_bins(),
];
