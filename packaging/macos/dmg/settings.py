# dmgbuild settings for the CleanCraft disk image: the window, its background, and where the app and the Applications
# link sit, which match background.html. scripts/release.sh runs it from the repository root.

import os.path

app = defines["app"]  # noqa: F821 (dmgbuild provides it)

format = "UDZO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = "assets/app-icon/cleancraft.icns"

background = "packaging/macos/dmg/background.tiff"
# The content is 660x400 (the background); the height adds the title bar.
window_rect = ((200, 160), (660, 428))
default_view = "icon-view"
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
show_icon_preview = False

icon_size = 96
text_size = 13
arrange_by = None
icon_locations = {
    os.path.basename(app): (338, 214),
    "Applications": (558, 214),
}
