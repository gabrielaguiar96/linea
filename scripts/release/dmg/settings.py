# The .dmg's window, for dmgbuild, which writes it without the Finder (make-dmg.sh runs it, with `app` and `icon`).
import os

app = defines["app"]  # noqa: F821 (dmgbuild's)
name = os.path.basename(app)

format = "UDZO"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = defines["icon"]  # noqa: F821

# With background@2x.png beside it, for the finer screens.
background = defines["background"]  # noqa: F821
default_view = "icon-view"
# 420 points of drawing, and the title bar's 28.
window_rect = ((240, 180), (660, 448))
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False
arrange_by = None
icon_size = 128
text_size = 13
icon_locations = {name: (176, 250), "Applications": (484, 250)}
