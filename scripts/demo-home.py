"""Fills a new folder like a home folder of the system this runs on, for pictures of the window: demo-home.py <folder>.

Everything in it is made up. An existing folder is refused, so that nobody's real files are ever mixed with it."""
import os
import pathlib
import sys

home = pathlib.Path(sys.argv[1])
home.mkdir(parents=True)
MB = 1_000_000


def file(place: str, size: float, seed: str = "") -> None:
    path = home / place
    path.parent.mkdir(parents=True, exist_ok=True)
    block = os.urandom(MB) if not seed else (seed * MB)[:MB].encode()[:MB]
    with path.open("wb") as out:
        for _ in range(int(size)):
            out.write(block)
        out.write(block[: int(size % 1 * MB)])


def common(downloads: str) -> None:
    file(f"{downloads}/holiday.mp4", 90)
    file(f"{downloads}/setup-1.4.exe" if os.name == "nt" else f"{downloads}/tool-1.4.AppImage", 55)
    file("Documents/thesis.pdf", 12, "thesis")
    file(f"{downloads}/thesis (1).pdf", 12, "thesis")
    file("Music/concert.flac", 38)
    file("Pictures/2026/raw.tif", 21)
    file("code/shop/target/debug/shop", 64)
    # Cargo's own mark. Without it nobody takes a folder with this name for a build.
    file("code/shop/target/CACHEDIR.TAG", 0.001)
    file("code/shop/Cargo.toml", 0.001)
    file("code/shop/src/main.rs", 0.002)


if os.name == "nt":
    common("Downloads")
    file("AppData/Local/npm-cache/_cacache/a", 33)
    file("AppData/Local/Temp/old/a.tmp", 14)
    file("AppData/Roaming/Painter/data.bin", 27)
    file("AppData/Local/Microsoft/Windows/x.dat", 9)
    file("AppData/Local/Microsoft/Windows/INetCache/IE/page", 6)
    chrome = "AppData/Local/Google/Chrome/User Data"
    file(f"{chrome}/Local State", 0.001)
    file(f"{chrome}/Default/Preferences", 0.001)
    file(f"{chrome}/Default/Cache/Cache_Data/data_1", 48)
    file(f"{chrome}/Default/Code Cache/js/a", 17)
    file("AppData/Local/JetBrains/WebStorm2026.2/index/a", 26)
    file("AppData/Local/JetBrains/WebStorm2026.2/LocalHistory/changes", 3)
    file("AppData/Local/Discord/Update.exe", 1)
    file("AppData/Local/Discord/app-1.0.9/Discord.exe", 31)
    file("AppData/Local/Discord/app-1.0.10/Discord.exe", 32)
    file("Downloads/node-v26.msi", 29)
else:
    # A desktop in Turkish names its folders in Turkish.
    common("İndirilenler")
    file(".config/painter/settings", 0.01)
    (home / ".config/user-dirs.dirs").write_text('XDG_DOWNLOAD_DIR="$HOME/İndirilenler"\n', encoding="utf-8")
    file(".cache/pip/http/a", 33)
    file(".cache/google-chrome/Default/Cache/Cache_Data/data_1", 48)
    file(".cache/mozilla/firefox/a1b2.default-release/cache2/entries/a", 22)
    file(".cache/thumbnails/large/a.png", 5)
    file(".cache/JetBrains/WebStorm2026.2/index/a", 26)
    file(".cache/JetBrains/WebStorm2026.2/LocalHistory/changes", 3)
    file(".cache/painter/brushes", 11)
    file(".config/Slack/Cache/Cache_Data/a", 19)
    file("İndirilenler/tool_1.4_amd64.deb", 29)
    file(".local/share/Painter/data.bin", 27)
    file(".local/share/Trash/files/old.iso", 14)
    # An app from Flatpak, and what one that is gone left behind.
    boxed = ".local/share/flatpak"
    file(f"{boxed}/app/org.example.Easel/current/active/files/bin/easel", 41)
    entry = home / boxed / "exports/share/applications/org.example.Easel.desktop"
    entry.parent.mkdir(parents=True)
    entry.write_text("[Desktop Entry]\nType=Application\nName=Easel\nExec=flatpak run org.example.Easel\n", encoding="utf-8")
    file(".var/app/org.example.Gone/data/pictures", 18)
print(home.resolve())
