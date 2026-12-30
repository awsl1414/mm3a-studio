#!/bin/sh
set -e

# 仅在 udevadm 可用且 udevd 控制套接字存在时触发重载；
# chroot / Docker / 无 systemd 环境下必须优雅返回 0，避免安装包事务失败。
if command -v udevadm >/dev/null 2>&1 && { [ -e /run/udev/control ] || [ -e /run/udev/io.systemd.Udev ]; }; then
  udevadm control --reload-rules >/dev/null 2>&1 || true
  udevadm trigger --subsystem-match=hidraw --subsystem-match=usb --action=change >/dev/null 2>&1 || true
fi

exit 0
