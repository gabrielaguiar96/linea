# The least system the packages are for, with no GStreamer: what plays there, the package brought (AppImage) or asked for
# (.deb). Beyond a display and D-Bus for the run (scripts/headless/run-linux.sh), only what every desktop has and the
# AppImage leaves out on purpose (linuxdeploy's exclude list, and the kinds of file, without which its GTK reads no
# image and ends).
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      xvfb dbus dbus-x11 curl ca-certificates file \
      libgl1 libegl1 libgl1-mesa-dri libgbm1 libfontconfig1 libfreetype6 libharfbuzz0b libfribidi0 fonts-dejavu-core shared-mime-info \
      libx11-6 libx11-xcb1 libxcb1 libasound2t64
RUN ! dpkg -l '*gstreamer*' 2>/dev/null | grep '^ii'
