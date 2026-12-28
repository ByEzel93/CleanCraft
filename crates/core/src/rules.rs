//! What the Cleanup module looks for. Written for CleanCraft from the documented or
//! default cache locations of macOS and common developer tools. Which kinds of junk there
//! are, and what may be selected without asking, was compared with CleanMyMac (MECHANICS.md).
use crate::host::Host;

mod linux;
mod windows;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// Known malware. It goes first.
    Threats,
    /// What browsers remember about their person.
    BrowserData,
    /// Large files that are only in a cloud drive.
    CloudFiles,
    /// Files that a cloud drive has and that take room on this Mac too. Only this copy goes.
    LocalCopies,
    AppCaches,
    /// Caches in the folder for everyone.
    SystemCaches,
    Logs,
    /// Logs of macOS and of what works for everyone.
    SystemLogs,
    /// What programs put aside for a moment and forgot.
    Temporary,
    BrokenAgents,
    BrokenPreferences,
    OldBackups,
    /// The home folders of people whose accounts were removed, which macOS puts into disk images.
    DeletedUsers,
    /// Versions of an app that its last update left behind.
    OldVersions,
    /// Downloads that were never finished.
    HalfDownloads,
    AiTools,
    AiModels,
    /// What apps carry for other kinds of Macs and in languages nobody here reads. After the old versions: the app is
    /// swapped for a copy, and what was found inside of it isn't the same any more.
    AppExtras,
    Xcode,
    DevTools,
    MailDownloads,
    /// Apps nobody opened for half a year.
    UnusedApps,
    /// All other apps.
    Apps,
    /// What apps that are gone left in the home folder.
    AppLeftovers,
    /// Audio effects, screen savers and the like that somebody added to macOS.
    PlugIns,
    DiskImages,
    Trash,
    // The rest are a person's own files. They are found by looking and comparing, not by a rule.
    /// Picked by hand on the Disk Map.
    DiskMap,
    LargeFiles,
    OldDownloads,
    /// Pictures and films of the screen.
    Screenshots,
    /// What tools built inside projects and can build again.
    Projects,
    /// Working copies that git put beside a repository.
    Worktrees,
    /// After the ones above: by then it is settled whether the picture that stays did stay.
    SimilarPhotos,
    /// Cleaned last, so that one of each is sure to stay.
    Duplicates,
}

impl Category {
    pub const ALL: [Self; 35] = [
        Self::Threats,
        Self::BrowserData,
        Self::CloudFiles,
        Self::LocalCopies,
        Self::AppCaches,
        Self::SystemCaches,
        Self::Logs,
        Self::SystemLogs,
        Self::Temporary,
        Self::BrokenAgents,
        Self::BrokenPreferences,
        Self::OldBackups,
        Self::DeletedUsers,
        Self::OldVersions,
        Self::HalfDownloads,
        Self::AiTools,
        Self::AiModels,
        Self::AppExtras,
        Self::Xcode,
        Self::DevTools,
        Self::MailDownloads,
        Self::UnusedApps,
        Self::Apps,
        Self::AppLeftovers,
        Self::PlugIns,
        Self::DiskImages,
        Self::Trash,
        Self::DiskMap,
        Self::LargeFiles,
        Self::OldDownloads,
        Self::Screenshots,
        Self::Projects,
        Self::Worktrees,
        Self::SimilarPhotos,
        Self::Duplicates,
    ];

    /// An installed app, which goes together with its files.
    pub fn is_app(self) -> bool {
        matches!(self, Self::UnusedApps | Self::Apps)
    }

    /// English, which is also the translation key.
    pub fn title(self) -> &'static str {
        match self {
            Self::Threats => "Malware",
            Self::BrowserData => "Browser data",
            Self::CloudFiles => "Large files in the cloud",
            Self::LocalCopies => "Local copies of cloud files",
            Self::AppCaches => "App caches",
            Self::SystemCaches => "System caches",
            Self::Logs => "Logs",
            Self::SystemLogs => "System logs",
            Self::Temporary => "Temporary files",
            Self::Xcode => "Xcode leftovers",
            Self::DevTools => "Developer tools",
            Self::Projects => "Builds in projects",
            Self::Worktrees => "Forgotten git worktrees",
            Self::AiTools => "AI tool leftovers",
            Self::AiModels => "Local AI models",
            Self::MailDownloads => "Attachments opened in Mail",
            Self::DiskImages => "Installer images",
            Self::BrokenAgents => "Orphaned launch agents",
            Self::BrokenPreferences => "Damaged settings files",
            Self::OldBackups => "Old iPhone and iPad backups",
            Self::DeletedUsers => "Folders of deleted users",
            Self::AppExtras => "Unneeded parts of apps",
            Self::OldVersions => "Old versions of apps",
            Self::HalfDownloads => "Unfinished downloads",
            Self::Trash => "Trash",
            Self::UnusedApps => "Unused apps",
            Self::Apps => "Apps",
            Self::AppLeftovers => "Left by removed apps",
            Self::PlugIns => "Plug-ins",
            Self::LargeFiles => "Large files",
            Self::OldDownloads => "Downloads",
            Self::Screenshots => "Screenshots and recordings",
            Self::DiskMap => "Picked on the Disk Map",
            Self::SimilarPhotos => "Similar pictures",
            Self::Duplicates => "Extra copies",
        }
    }

    /// The name written to the history file. Never change one: old files would lose their entries.
    pub fn key(self) -> &'static str {
        match self {
            Self::Threats => "threats",
            Self::BrowserData => "browser-data",
            Self::CloudFiles => "cloud-files",
            Self::LocalCopies => "local-copies",
            Self::AppCaches => "app-caches",
            Self::SystemCaches => "system-caches",
            Self::Logs => "logs",
            Self::SystemLogs => "system-logs",
            Self::Temporary => "temporary",
            Self::Xcode => "xcode",
            Self::DevTools => "dev-tools",
            Self::Projects => "projects",
            Self::Worktrees => "worktrees",
            Self::AiTools => "ai-tools",
            Self::AiModels => "ai-models",
            Self::MailDownloads => "mail-downloads",
            Self::DiskImages => "disk-images",
            Self::BrokenAgents => "broken-agents",
            Self::BrokenPreferences => "broken-preferences",
            Self::OldBackups => "old-backups",
            Self::DeletedUsers => "deleted-users",
            Self::AppExtras => "app-extras",
            Self::OldVersions => "old-versions",
            Self::HalfDownloads => "half-downloads",
            Self::Trash => "trash",
            Self::UnusedApps => "unused-apps",
            Self::Apps => "apps",
            Self::AppLeftovers => "app-leftovers",
            Self::PlugIns => "plug-ins",
            Self::LargeFiles => "large-files",
            Self::OldDownloads => "old-downloads",
            Self::Screenshots => "screenshots",
            Self::DiskMap => "disk-map",
            Self::SimilarPhotos => "similar-photos",
            Self::Duplicates => "duplicates",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Safety {
    /// Rebuilt automatically by its owner; selected by default.
    Safe,
    /// May hold something the person wants; never selected by default.
    Review,
}

#[derive(Clone, Copy, Debug)]
pub enum Pick {
    /// Every direct child of the folder is one item.
    Children,
    /// Every direct child but those with these names.
    Except(&'static [&'static str]),
    /// Direct child files with one of these extensions.
    Files(&'static [&'static str]),
    /// Direct children with exactly these names.
    Named(&'static [&'static str]),
    /// The caches of an app built on Chromium. Nothing when the folder isn't one's data folder.
    Chromium,
    /// Copies Mail made of attachments. One that was never changed is `Safe`: the mail has the original.
    Attachments,
    /// LaunchAgent plists whose program no longer exists.
    DeadAgents,
    /// Property lists that macOS itself can't read.
    BrokenPreferences,
    /// Versions older than the one this home-relative link starts.
    OldVersions(&'static str),
    /// Backups of a device that has a newer, finished one.
    OldBackups,
    /// Versions of a Homebrew package older than the one in use.
    OldKegs,
    /// Versions of an editor's extensions that the editor itself wrote off.
    WrittenOff,
    /// Simulators whose system is no longer installed.
    DeadSimulators,
    /// Engines of a browser older than the one the browser itself says it uses.
    OldEngines,
    /// Folders named after a version, like `2.1.9` or `WebStorm2025.2`, that have a newer one beside them.
    Superseded,
    /// What browsers and download tools call a file they haven't finished, untouched for a week.
    Unfinished,
    /// Films for the desktop picture and the screen saver that neither of them uses.
    SpareFilms,
    /// Tools that `npx` fetched to run them.
    NpxTools,
    /// Logs that were closed and put aside: `system.log.3.gz`, `keybagd.log.0`.
    ClosedLogs,
    /// Every direct child in which nothing was changed or made for a week.
    Untouched,
    /// Versions of an app beside a newer one, with the updater that put them there: `app-1.2.3`.
    OutrunApps,
    /// Installers of Windows. A program that may be one goes by its name.
    Setups,
    /// What lies in a Recycle Bin, under names that Windows made up.
    Binned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Home,
    /// `/Library`, the folder for everyone on this Mac.
    Shared,
    /// `/private/var/log`, where macOS and its helpers write.
    SystemLog,
    /// Where Homebrew keeps its packages: `/opt/homebrew`, or `/usr/local` on older Macs.
    Homebrew,
    /// `/Users`, where everybody's home folder is.
    Users,
    /// The folders for apps: `/Applications`, and the one in the home folder.
    Apps,
    /// The person's own cache folder outside the home folder, `getconf DARWIN_USER_CACHE_DIR`.
    UserCache,
    /// The person's folder for downloads, whatever it is called.
    Downloads,
    Desktop,
    /// The person's own trash on every disk, where it isn't simply a folder in the home folder.
    Bins,
}

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub category: Category,
    pub base: Base,
    /// Relative to the base. A part may hold one `*`, which stands for any folder name.
    pub folder: &'static str,
    pub pick: Pick,
    pub safety: Safety,
    /// The bundle id or program that works with these files. While it runs they are in use.
    pub owner: Option<&'static str>,
    /// Whose files these are, for folders whose items have names like `blobs`.
    pub app: Option<&'static str>,
    /// Its items belong together: while one is open, all are in use.
    pub is_one: bool,
}

const fn rule(category: Category, folder: &'static str, pick: Pick, safety: Safety) -> Rule {
    Rule { category, base: Base::Home, folder, pick, safety, owner: None, app: None, is_one: false }
}

impl Rule {
    const fn of(self, owner: &'static str) -> Self {
        Self { owner: Some(owner), ..self }
    }
    const fn named(self, app: &'static str) -> Self {
        Self { app: Some(app), ..self }
    }
    const fn as_one(self) -> Self {
        Self { is_one: true, ..self }
    }
    const fn for_everyone(self) -> Self {
        Self { base: Base::Shared, ..self }
    }
    const fn of_the_system(self) -> Self {
        Self { base: Base::SystemLog, ..self }
    }
    const fn of_homebrew(self) -> Self {
        Self { base: Base::Homebrew, ..self }
    }
    const fn among_apps(self) -> Self {
        Self { base: Base::Apps, ..self }
    }
    const fn among_users(self) -> Self {
        Self { base: Base::Users, ..self }
    }
    const fn in_downloads(self) -> Self {
        Self { base: Base::Downloads, ..self }
    }
    const fn on_desktop(self) -> Self {
        Self { base: Base::Desktop, ..self }
    }
    const fn in_bins(self) -> Self {
        Self { base: Base::Bins, ..self }
    }
    const fn in_user_cache(self) -> Self {
        Self { base: Base::UserCache, ..self }
    }
}

/// Folders Chromium fills again by itself.
pub const CHROMIUM_CACHES: &[&str] = &[
    "Cache",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GraphiteDawnCache",
    "GrShaderCache",
    "ShaderCache",
    "component_crx_cache",
    "extensions_crx_cache",
];

/// Apple's services that keep caches under a name without `com.apple.`.
const APPLE: &[&str] =
    &["AMSDataMigratorTool", "Animoji", "CloudKit", "FamilyCircle", "GameKit", "GeoServices", "PassKit", "askpermissiond", "familycircled", "ssu"];

/// Apple's caches that hold more than copies: what is still to be sent to iCloud, homes, families, cards and sign-ins,
/// and the lists of dangerous websites, which protect whoever surfs next.
const APPLE_KEEPS: &[&str] = &[
    "AMSDataMigratorTool",
    "CloudKit",
    "FamilyCircle",
    "GameKit",
    "PassKit",
    "askpermissiond",
    "familycircled",
    "ssu",
    "com.apple.HomeKit",
    "com.apple.Safari.SafeBrowsing",
    "com.apple.homed",
    "com.apple.akd",
    "com.apple.bird",
    "com.apple.cloudd",
    "com.apple.iCloud",
    "com.apple.icloud",
    "com.apple.passd",
    "com.apple.remindd",
    "com.apple.ap.",
    "com.apple.Passwords",
    "com.apple.accountsd",
    "com.apple.appleaccount",
    "com.apple.biome",
    "com.apple.Biome",
    "com.apple.communicationtrustd",
    "com.apple.transparencyd",
];

/// Whether a person should decide about a cache of macOS, because it isn't surely only a copy.
pub fn is_kept_cache(name: &str) -> bool {
    APPLE_KEEPS.iter().any(|k| name.starts_with(k))
}

/// Whether something belongs to macOS.
pub fn is_apple(name: &str) -> bool {
    name.starts_with("com.apple.") || APPLE.contains(&name)
}

use Category::{AiModels, AiTools, AppCaches, BrokenAgents, DevTools, DiskImages, Logs, MailDownloads, SystemCaches, SystemLogs, Trash, Xcode};
use Pick::{
    Attachments, Children, Chromium, ClosedLogs, DeadAgents, DeadSimulators, Except, Files, Named, NpxTools, OldEngines, OldKegs, OldVersions, Superseded,
    WrittenOff,
};
use Safety::{Review, Safe};

const XCODE: &str = "com.apple.dt.Xcode";
const INSTALLERS: Pick = Files(&["dmg", "iso", "xip", "pkg", "mpkg"]);

/// What the editors of JetBrains, and Android Studio, make again by themselves.
const EDITOR_CACHES: Pick = Named(&[
    "index",
    "log",
    "tmp",
    "compile-server",
    "jcef_cache",
    "jcef_cache_temp",
    "splash",
    "icon-cache-v2.db",
    "json-schema-cache",
    "composer_packages",
    // The model that completes lines. The editor fetches it again.
    "full-line",
]);
/// Pictures and pages Firefox and Thunderbird fetch or draw again.
const GECKO_CACHES: Pick = Named(&["cache2", "startupCache", "thumbnails"]);
/// Earlier versions of a person's code, also of what was never committed. `caches` holds the texts, `LocalHistory` the
/// list of them.
const EDITOR_REST: Pick = Except(&["LocalHistory", "caches"]);

/// Tools that keep their files in the same place on every system.
const EVERYWHERE: &[Rule] = &[
    rule(DevTools, ".cache/puppeteer", Children, Review).named("Puppeteer"),
    // Tools started with uvx run from inside this cache.
    rule(DevTools, ".cache/uv", Children, Review).of("uv").named("uv"),
    rule(DevTools, ".npm/_cacache", Children, Safe).of("npm").named("npm"),
    rule(DevTools, ".cargo/registry/cache", Children, Safe).of("cargo").named("Cargo"),
    rule(DevTools, ".gradle/caches", Children, Review).named("Gradle"),
    rule(DevTools, ".gradle/wrapper/dists", Children, Review).named("Gradle"),
    rule(DevTools, ".bun/install", Named(&["cache"]), Review).of("bun").named("Bun"),
    rule(DevTools, "go/pkg/mod/cache", Named(&["download"]), Review).of("go").named("Go"),
    rule(DevTools, ".cargo/registry", Named(&["src"]), Review).of("cargo").named("Cargo"),
    rule(DevTools, ".cargo/git", Named(&["checkouts", "db"]), Review).of("cargo").named("Cargo"),
    rule(DevTools, ".composer/cache", Children, Review).named("Composer"),
    rule(DevTools, ".cocoapods/repos", Children, Review).of("pod").named("CocoaPods"),
    rule(DevTools, ".cache/prisma", Children, Review).named("Prisma"),
    rule(DevTools, ".npm/_npx", NpxTools, Review).of("npx").named("npx"),
    rule(DevTools, ".cache/node", Named(&["corepack"]), Review).named("Node"),
    rule(DevTools, ".cache/selenium", Children, Review).named("Selenium"),
    rule(DevTools, ".cache/pre-commit", Children, Review).of("pre-commit").named("pre-commit"),
    rule(DevTools, ".yarn/berry", Named(&["cache"]), Review).of("yarn").named("Yarn"),
    // Maven also keeps here what somebody built on this computer for other projects.
    rule(DevTools, ".m2", Named(&["repository"]), Review).named("Maven"),
    rule(DevTools, ".ivy2", Named(&["cache"]), Review).named("Ivy"),
    rule(DevTools, ".nuget", Named(&["packages"]), Review).of("dotnet").named("NuGet"),
    rule(DevTools, ".pub-cache", Named(&["hosted"]), Review).of("dart").named("Dart"),
    rule(DevTools, ".terraform.d", Named(&["plugin-cache"]), Review).of("terraform").named("Terraform"),
    rule(DevTools, "miniconda3", Named(&["pkgs"]), Review).of("conda").named("Conda"),
    rule(DevTools, "anaconda3", Named(&["pkgs"]), Review).of("conda").named("Conda"),
    rule(DevTools, "miniforge3", Named(&["pkgs"]), Review).of("conda").named("Conda"),
    // The memory of a phone as it was when its emulator was closed. Without it the phone starts from scratch, with
    // everything that is saved on it.
    rule(DevTools, ".android/avd/*.avd", Named(&["snapshots"]), Review),
    rule(DevTools, ".android", Named(&["cache", "build-cache"]), Review).named("Android"),
    // The editor clears them when it starts, unless one of its windows stays open for weeks.
    rule(DevTools, ".vscode/extensions", WrittenOff, Review).of("com.microsoft.VSCode").named("VS Code"),
    rule(DevTools, ".vscode-insiders/extensions", WrittenOff, Review).of("com.microsoft.VSCodeInsiders").named("VS Code Insiders"),
    rule(DevTools, ".vscode-oss/extensions", WrittenOff, Review).of("com.vscodium").named("VSCodium"),
    rule(DevTools, ".cursor/extensions", WrittenOff, Review).of("Cursor").named("Cursor"),
    rule(DevTools, ".windsurf/extensions", WrittenOff, Review).of("Windsurf").named("Windsurf"),
    rule(AiTools, ".claude/debug", Children, Safe).of("claude").named("Claude Code"),
    rule(AiTools, ".claude/telemetry", Children, Safe).of("claude").named("Claude Code"),
    rule(AiTools, ".claude/shell-snapshots", Children, Safe).of("claude").named("Claude Code"),
    rule(AiTools, ".codex/cache", Named(&["codex_apps_tools", "codex_apps_server_info"]), Safe).of("codex").named("Codex"),
    rule(AiTools, ".codex/packages/standalone/releases", OldVersions(".codex/packages/standalone/current"), Safe).named("Codex"),
    // Python, Node and Office tools that Codex fetches when a task needs them.
    rule(AiTools, ".cache/codex-runtimes", Children, Review).of("codex").named("Codex"),
    // Films of what the agent did in its browser.
    rule(AiTools, ".gemini/antigravity*", Named(&["browser_recordings"]), Review).of("Antigravity"),
    rule(AiTools, ".codex/tmp", Children, Safe).of("codex").named("Codex"),
    rule(AiTools, ".local/share/opencode/log", Children, Safe).of("opencode").named("opencode"),
    // The browsers that AI agents drive.
    rule(AiTools, ".gemini/antigravity-browser-profile", Named(CHROMIUM_CACHES), Safe).named("Antigravity"),
    rule(AiTools, ".gemini/antigravity-browser-profile/Default", Named(CHROMIUM_CACHES), Safe).named("Antigravity"),
    rule(AiTools, ".cache/chrome-devtools-mcp/chrome-profile", Named(CHROMIUM_CACHES), Safe).named("Chrome DevTools"),
    rule(AiTools, ".cache/chrome-devtools-mcp/chrome-profile/Default", Named(CHROMIUM_CACHES), Safe).named("Chrome DevTools"),
    rule(AiModels, ".ollama/models", Children, Review).named("Ollama"),
    rule(AiModels, ".lmstudio/models", Children, Review).named("LM Studio"),
    rule(AiModels, ".cache/huggingface/hub", Children, Review).named("Hugging Face"),
    rule(AiModels, ".cache/torch", Named(&["hub"]), Review).named("PyTorch"),
    rule(AiModels, ".cache/whisper", Children, Review).named("Whisper"),
    rule(Category::HalfDownloads, "", Pick::Unfinished, Review).in_downloads(),
];

const MAC: &[Rule] = &[
    // Shared by all projects and slow to build again.
    rule(Xcode, "Library/Developer/Xcode/DerivedData", Named(&["ModuleCache.noindex", "SymbolCache.noindex"]), Review).of(XCODE),
    rule(Xcode, "Library/Developer/Xcode/DerivedData", Children, Safe).of(XCODE),
    rule(Xcode, "Library/Developer/CoreSimulator/Caches", Children, Review).of("com.apple.iphonesimulator"),
    rule(Xcode, "Library/Developer/CoreSimulator/Devices", DeadSimulators, Review).of("com.apple.iphonesimulator"),
    rule(Xcode, "Library/Developer/Xcode/* DeviceSupport", Children, Review).of(XCODE),
    rule(Xcode, "Library/Developer/Xcode/* Device Logs", Children, Review).of(XCODE),
    rule(Xcode, "Library/Developer/Xcode/DocumentationCache", Children, Review).of(XCODE),
    rule(Xcode, "Library/Developer/Xcode/Archives", Children, Review).of(XCODE),
    rule(Xcode, "Library/Developer/Xcode/UserData", Named(&["Previews"]), Review).of(XCODE),
    // Simulators that Xcode copied to run tests side by side.
    rule(Xcode, "Library/Developer/XCTestDevices", Children, Review).of(XCODE).named("XCTest"),
    // The compiler builds it again by itself, a module at a time.
    rule(Xcode, "clang", Children, Safe).in_user_cache().named("Clang"),
    rule(DevTools, "Library/Caches/Homebrew", Children, Safe).of("brew").named("Homebrew"),
    rule(DevTools, "Library/Caches/go-build", Children, Safe).of("go").named("Go"),
    rule(DevTools, "Library/Caches/pip", Children, Safe).of("pip").named("pip"),
    rule(DevTools, "Library/Caches/Yarn", Children, Safe).of("yarn").named("Yarn"),
    rule(DevTools, "Library/Caches/CocoaPods", Children, Safe).of("pod").named("CocoaPods"),
    rule(DevTools, "Library/Caches/JetBrains/*", EDITOR_CACHES, Safe).as_one(),
    rule(DevTools, "Library/Caches/JetBrains/*", EDITOR_REST, Review).as_one(),
    rule(DevTools, "Library/Caches/Google/AndroidStudio*", EDITOR_CACHES, Safe).as_one(),
    rule(DevTools, "Library/Caches/Google/AndroidStudio*", EDITOR_REST, Review).as_one(),
    // Poetry also keeps the Python of each project here, and projects that use pdm may only link to what it fetched.
    rule(DevTools, "Library/Caches/pypoetry", Named(&["cache", "artifacts"]), Safe).named("Poetry"),
    rule(DevTools, "Library/Caches/pypoetry", Children, Review).named("Poetry"),
    rule(DevTools, "Library/Caches/pdm", Children, Review).named("PDM"),
    // With the Java that it installed for somebody.
    rule(DevTools, "Library/Caches/Coursier", Children, Review).named("Coursier"),
    // Browsers that test tools downloaded. They don't come back until someone installs them again.
    rule(DevTools, "Library/Caches/ms-playwright", Children, Review).named("Playwright"),
    rule(DevTools, "Library/Caches/Cypress", Children, Review).named("Cypress"),
    // What the editor fetched to install an extension, and its program in a faster form, once for every version.
    rule(DevTools, "Library/Application Support/Code", Named(&["CachedData", "CachedExtensionVSIXs"]), Review).named("VS Code"),
    rule(DevTools, "Library/Application Support/Cursor", Named(&["CachedData", "CachedExtensionVSIXs"]), Review).named("Cursor"),
    rule(DevTools, "Cellar/*", OldKegs, Review).of_homebrew(),
    rule(DevTools, "Library/pnpm/store", Children, Review).of("pnpm").named("pnpm"),
    rule(AiTools, "Library/Caches/claude-cli-nodejs", Children, Safe).of("claude").named("Claude Code"),
    rule(AiTools, ".local/share/claude/versions", OldVersions(".local/bin/claude"), Safe).named("Claude Code"),
    rule(AiTools, "Library/Application Support/Claude/claude-code", Superseded, Review).named("Claude"),
    rule(AiTools, "Library/Application Support/Claude/claude-code-vm", Superseded, Review).named("Claude"),
    rule(MailDownloads, "Library/Containers/com.apple.mail/Data/Library/Mail Downloads", Attachments, Review),
    rule(MailDownloads, "Library/Mail Downloads", Attachments, Review),
    rule(DiskImages, "", INSTALLERS, Review).in_downloads(),
    rule(DiskImages, "", INSTALLERS, Review).on_desktop(),
    // The browser clears them itself the next time it is opened after an update, if nothing goes wrong.
    rule(Category::OldVersions, "*.app/Contents/Frameworks/*.framework/Versions", OldEngines, Review).among_apps(),
    rule(Category::OldVersions, "Library/Application Support/JetBrains", Superseded, Review).named("JetBrains"),
    rule(BrokenAgents, "Library/LaunchAgents", DeadAgents, Review),
    rule(Category::BrokenPreferences, "Library/Preferences", Pick::BrokenPreferences, Review),
    rule(Category::BrokenPreferences, "Library/Preferences/ByHost", Pick::BrokenPreferences, Review),
    rule(Category::OldBackups, "Library/Application Support/MobileSync/Backup", Pick::OldBackups, Review),
    // macOS doesn't make this folder again, and without it no app's crash is written down any more.
    rule(Logs, "Library/Logs/DiagnosticReports", Files(&["ips", "crash", "diag", "spin", "hang"]), Safe),
    rule(Logs, "Library/Logs", Children, Safe),
    rule(Logs, "Library/Containers/*/Data/Library/Logs", Children, Safe),
    // Media that is fetched again when it is needed, which can take long.
    rule(AppCaches, "Library/Application Support/Spotify/PersistentCache", Children, Review).of("com.spotify.client").named("Spotify"),
    rule(AppCaches, "Library/Application Support/Adobe/Common", Named(&["Media Cache", "Media Cache Files"]), Review).named("Adobe"),
    rule(AppCaches, "Library/Application Support/com.apple.wallpaper/aerials/videos", Pick::SpareFilms, Review).named("Aerials"),
    // `vfs` holds what is still to be sent to a cloud.
    rule(AppCaches, "Library/Caches/rclone", Except(&["vfs", "vfsMeta"]), Review).of("rclone").named("rclone"),
    rule(AppCaches, "Library/Application Support/*", Chromium, Safe),
    rule(AppCaches, "Library/Containers/*/Data/Library/Caches", Children, Safe),
    rule(AppCaches, "Library/Caches", Children, Safe),
    rule(AppCaches, "", Children, Safe).in_user_cache(),
    rule(SystemCaches, "Caches", Children, Safe).for_everyone(),
    rule(SystemLogs, "Logs", Children, Safe).for_everyone(),
    rule(SystemLogs, "", ClosedLogs, Safe).of_the_system(),
    rule(Category::DeletedUsers, "Deleted Users", Files(&["dmg"]), Review).among_users(),
    rule(Trash, ".Trash", Children, Safe),
];

impl Rule {
    /// The names of the program that works with these files. A Mac knows its apps by ids, other systems by their files.
    pub fn owners(&self) -> impl Iterator<Item = &'static str> + use<> {
        let elsewhere: &[&str] = match self.owner {
            Some("com.microsoft.VSCode") => &["code"],
            Some("com.microsoft.VSCodeInsiders") => &["code - insiders", "code-insiders"],
            Some("com.vscodium") => &["codium", "vscodium"],
            // Their folders have the names of the editors, their programs don't.
            Some("jetbrains") => &[
                "idea64",
                "webstorm64",
                "pycharm64",
                "phpstorm64",
                "clion64",
                "goland64",
                "rider64",
                "rubymine64",
                "datagrip64",
                "dataspell64",
                "rustrover64",
                "aqua64",
                "writerside64",
                "mps64",
            ],
            _ => &[],
        };
        self.owner.into_iter().chain(elsewhere.iter().copied())
    }
}

/// The rules for a system. Order matters: the first rule to reach a path owns it, so specific rules come first.
pub fn rules(host: Host) -> impl Iterator<Item = &'static Rule> {
    let own = match host {
        Host::Mac => MAC,
        Host::Windows => windows::WINDOWS,
        Host::Linux => linux::LINUX,
    };
    EVERYWHERE.iter().chain(own)
}

/// Whether Cleanup can find this kind of file on a system.
pub fn is_looked_for(category: Category, host: Host) -> bool {
    // Parts of apps aren't found by a rule.
    rules(host).any(|r| r.category == category) || (host == Host::Mac && category == Category::AppExtras)
}

/// Whether a file with this name puts something on Windows. Any program could be one, so it has to say so.
pub fn is_setup(name: &str) -> bool {
    let name = name.to_lowercase();
    match name.rsplit_once('.') {
        Some((name, "exe")) => name.contains("setup") || name.contains("install"),
        Some((_, ending)) => ["msi", "msix", "msixbundle", "appx", "appxbundle", "iso"].contains(&ending),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTS: [Host; 3] = [Host::Mac, Host::Windows, Host::Linux];

    #[test]
    fn setups_say_what_they_are() {
        for name in ["VLC-3.0-Setup.exe", "installer.EXE", "node-v26.msi", "ubuntu.iso"] {
            assert!(is_setup(name), "{name}");
        }
        for name in ["rufus-4.6p.exe", "setup.txt", "setup", "install.sh"] {
            assert!(!is_setup(name), "{name}");
        }
    }

    #[test]
    fn rules_stay_inside_their_base() {
        for r in HOSTS.into_iter().flat_map(rules) {
            assert!(!r.folder.starts_with('/') && !r.folder.split('/').any(|part| part == ".." || part.matches('*').count() > 1), "{}", r.folder);
            assert!(!r.folder.is_empty() || !matches!(r.base, Base::Home | Base::Shared | Base::Users), "a rule may not cover the whole home folder");
        }
        // On Windows nothing but caches may be swept out of the folders where apps keep everything.
        let top = |r: &&Rule| r.base == Base::Home && r.folder.starts_with("AppData") && r.folder.split('/').count() < 4;
        for r in rules(Host::Windows).filter(top) {
            let whole = matches!(r.pick, Children | Except(_));
            assert!(!whole || r.app.is_some(), "{} is taken as a whole", r.folder);
        }
    }

    #[test]
    fn caches_with_more_than_copies_are_known() {
        for name in ["CloudKit", "com.apple.HomeKit", "com.apple.ap.adprivacyd", "com.apple.iCloudHelper"] {
            assert!(is_kept_cache(name), "{name}");
        }
        for name in ["com.apple.helpd", "GeoServices", "com.apple.parsecd", "com.apple.appstoreagent", "Google"] {
            assert!(!is_kept_cache(name), "{name}");
        }
    }

    /// Chats, sessions and settings live next to the junk of these tools.
    #[test]
    fn nothing_personal_is_covered() {
        let kept = [".claude", ".claude/projects", ".claude/file-history", ".codex", ".codex/sessions", ".gemini", ".gemini/tmp", "Documents"];
        assert!(HOSTS.into_iter().flat_map(rules).all(|r| !kept.contains(&r.folder)));
    }
}
