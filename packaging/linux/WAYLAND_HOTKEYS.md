# Linux 系统集成：`udev`、`mm3a-daemon` 与 Wayland 全局快捷键指南

本文档说明 Linux 桌面环境（X11 / Wayland）下 `mm3a-studio` 的最小权限设备接入、单拥有者守护进程配置以及全局快捷键绑定方式。

## 1. 安装与验证 `udev` 规则

MM3A USB 控制接口固定为 **`VID 0x35D8 / PID 0x012E`**（`HID Report 0x4B`）。必须通过 `udev` 授权当前登录会话访问，严禁使用 `sudo` 运行桌面应用或将节点设为 `0666`。

推荐通过发行安装包（自动内置并重载 `/usr/lib/udev/rules.d/70-mm3a-studio.rules`）、应用内一键授权，或在源码目录运行 `make install-udev`（`./packaging/linux/install-udev.sh`）自动配置；如需手动执行：

```bash
# 1. 安装规则文件（前缀须 < 73，早于 /usr/lib/udev/rules.d/73-seat-late.rules 以使 uaccess 生效）
sudo install -m 0644 packaging/linux/70-mm3a-studio.rules /etc/udev/rules.d/

# 2. 重新加载并触发事件
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=hidraw --subsystem-match=usb

# 3. 验证设备节点 ACL（插入 MM3A USB-C 后执行）
ls -l /dev/hidraw*
getfacl /dev/hidraw* 2>/dev/null | grep -E "file:|user:$(whoami)" || true
```

验证通过标准：目标 `hidraw` 节点所属设备在 `udevadm info -a -n /dev/hidrawX` 中包含 `ATTRS{idVendor}=="35d8"` 与 `ATTRS{idProduct}=="012e"`，权限为 `crw-rw----+`（`0660` + `uaccess` ACL）。

## 2. 启用用户级 `mm3a-daemon`

桌面双窗口（`main` / `popover`）、`mm3a-cli` 与快捷键脚本共用单拥有者守护进程，避免多进程竞争无序号、无校验和的 `HID 0x4B` 通道。

```bash
install -Dm 0644 packaging/linux/mm3a-daemon.service ~/.config/systemd/user/mm3a-daemon.service
systemctl --user daemon-reload
systemctl --user enable --now mm3a-daemon.service

# 检查运行状态与 Socket 权限（应为 0600 / srw-------）
systemctl --user status mm3a-daemon.service
ls -l "${XDG_RUNTIME_DIR}/mm3a-daemon.sock"
```

如果 `mm3a-daemon` 安装在 `~/.local/bin/mm3a-daemon` 等自定义路径，请用 drop-in 覆盖（不要直接修改 `/usr/lib/systemd/user/`）：

```bash
systemctl --user edit mm3a-daemon.service
```

写入：

```ini
[Service]
ExecStart=
ExecStart=%h/.local/bin/mm3a-daemon
```

## 3. Wayland 全局快捷键配置

Wayland 协议默认禁止普通应用全局监听键盘输入，因此推荐两条官方合规路径：

1. **XDG Desktop Portal `GlobalShortcuts` 接口**：桌面合成器支持时（GNOME 47+、KDE Plasma 6+、Hyprland Portal），应用通过 Portal 注册快捷键动作并交由系统设置统一授权与改键。
2. **合成器原生快捷键绑定 `mm3a-cli --backend daemon`**：在所有 Wayland 合成器下零延迟、确定性可用。

> **安全提醒（E-06）**：在原厂 `1.2.5` 固件上，**严禁**将 `HID 0x23` 绑定为连按音量键（否则每次变更都会擦写 BT8961B 内置 16 Mbit SPI NOR Flash）；请优先通过系统 PipeWire/ALSA 音量或升级 `v2-lite`/`v2-full` 后使用 UAC1 FU2 / `set-volume`。

### 常用 `mm3a-cli` 快捷键命令示例

以下命令与当前 `crates/mm3a-cli` 参数完全一致（实际调用路径请确保 `mm3a-cli` 位于 `PATH` 中）：

```bash
# 切换左右声道互换（安全分频重初始化）
mm3a-cli device --backend daemon set-lr on
mm3a-cli device --backend daemon set-lr off

# 切换输入源（仅 v2-lite / v2-full 支持）
mm3a-cli device --backend daemon set-source usb
mm3a-cli device --backend daemon set-source bt
mm3a-cli device --backend daemon set-source aux

# v2-full 易失硬件主音量（0..=16，零即时写盘）
mm3a-cli device --backend daemon set-volume 10
mm3a-cli device --backend daemon set-volume 0 --mute true

# 查询当前快照（JSON 信封供脚本 / 状态栏消费）
mm3a-cli --json device --backend daemon snapshot
```

### 各桌面环境配置参考

#### GNOME（Settings → Keyboard → View and Customize Shortcuts → Custom Shortcuts）

新建自定义快捷键，填写名称（如 `MM3A 切到 USB`）、命令（如 `/usr/bin/mm3a-cli device --backend daemon set-source usb`）与组合键。

#### KDE Plasma 6（系统设置 → 键盘 → 快捷键 → 添加新项 → 命令或脚本）

添加命令脚本或勾选 **MM3A Studio** 注册的 GlobalShortcuts Portal 条目，支持自定义触发键与禁用冲突检测。

#### Hyprland（`~/.config/hypr/hyprland.conf`）

```ini
# 示例：使用 Super+Alt 切换 MM3A 输入源与 L/R 声道
bind = SUPER ALT, U, exec, mm3a-cli device --backend daemon set-source usb
bind = SUPER ALT, B, exec, mm3a-cli device --backend daemon set-source bt
bind = SUPER ALT, L, exec, mm3a-cli device --backend daemon set-lr on
bind = SUPER ALT, R, exec, mm3a-cli device --backend daemon set-lr off
```

#### Sway（`~/.config/sway/config`）

```text
bindsym Mod4+Mod1+u exec mm3a-cli device --backend daemon set-source usb
bindsym Mod4+Mod1+b exec mm3a-cli device --backend daemon set-source bt
bindsym Mod4+Mod1+l exec mm3a-cli device --backend daemon set-lr on
bindsym Mod4+Mod1+r exec mm3a-cli device --backend daemon set-lr off
```

## 4. 故障排查

- **`hidapi` 打开失败或返回 `IDENTITY_REJECTED`**：确认 `udev` 规则已重载且重新插拔 USB-C；确认未在浏览器中打开 Web 版 MOONDROP Hub 占用 `HID 0x4B` 句柄。
- **`DAEMON_UNAVAILABLE`**：检查 `systemctl --user status mm3a-daemon.service` 与 `$XDG_RUNTIME_DIR` 是否一致（Wayland 会话与 SSH 终端可能存在变量差异）。
- **BlueZ 权限不足**：确认当前用户可正常使用系统蓝牙服务且 `bluetoothd` 处于运行状态。
