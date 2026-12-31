#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = [
#   "pillow>=11.0.0",
#   "resvg-py>=0.2.0",
# ]
# ///
"""
MM3A Studio 全平台品牌与图标资源确定性构建管线（SSOT）。

唯一真相源：
  - assets/brand/MM3A-AppIcon.icon/         Apple Icon Composer 分层 Liquid Glass 工程
  - assets/brand/mm3a-tray-template.svg     macOS 菜单栏纯黑单色模板图标（22pt / 44px @2x）
  - assets/brand/mm3a-android-monochrome.svg Android 13–17 Material You 单色矢量层（108dp）

生成产物：
  1. apps/studio/src-tauri/icons/{icon.icns,icon.ico,icon.png,32x32.png,128x128.png,128x128@2x.png,tray-icon.png,tray-icon-macos-template.png}
  2. apps/studio/src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset/（iOS 18/26/27 Default/Dark/Tinted + 全尺寸不透明 RGB 矩阵）
  3. apps/studio/src-tauri/gen/android/app/src/main/res/（Android 17 自适应前景/背景/Material You 单色层 + 遗留兜底）

用法：
  uv run scripts/generate_brand_assets.py
  uv run scripts/generate_brand_assets.py --preview-dir /tmp/mm3a-brand-previews
"""

from __future__ import annotations

import argparse
import json
import math
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import resvg_py
from PIL import Image, ImageChops, ImageDraw, ImageEnhance, ImageFilter

REPO_ROOT = Path(__file__).resolve().parent.parent
BRAND_DIR = REPO_ROOT / "assets" / "brand"
APP_ICON_BUNDLE = BRAND_DIR / "MM3A-AppIcon.icon"
TRAY_TEMPLATE_SVG = BRAND_DIR / "mm3a-tray-template.svg"
ANDROID_MONO_SVG = BRAND_DIR / "mm3a-android-monochrome.svg"

TAURI_ICONS_DIR = REPO_ROOT / "apps" / "studio" / "src-tauri" / "icons"
ANDROID_RES_DIR = (
    REPO_ROOT / "apps" / "studio" / "src-tauri" / "gen" / "android" / "app" / "src" / "main" / "res"
)
IOS_APPICON_DIR = (
    REPO_ROOT
    / "apps"
    / "studio"
    / "src-tauri"
    / "gen"
    / "apple"
    / "Assets.xcassets"
    / "AppIcon.appiconset"
)

ICTOOL_BIN = Path(
    "/Applications/Xcode.app/Contents/Applications/Icon Composer.app/Contents/Executables/ictool"
)

# Android 自适应前景严格收敛在 60dp / 108dp 中央安全盒内（66dp 安全圆之内）
ANDROID_FOREGROUND_SCALE = 0.72


def run_cmd(cmd: list[str], *, check: bool = True) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(cmd, capture_output=True, text=True)
    if check and result.returncode != 0:
        raise RuntimeError(
            f"命令执行失败 ({result.returncode}): {' '.join(cmd)}\n"
            f"stdout:\n{result.stdout}\nstderr:\n{result.stderr}"
        )
    return result


def export_ictool_png(
    output_path: Path,
    *,
    platform: str,
    rendition: str,
    design_generation: int = 27,
    tint_color: float | None = None,
    tint_strength: float | None = None,
) -> Image.Image:
    if not ICTOOL_BIN.is_file():
        raise FileNotFoundError(
            f"未找到 Xcode Icon Composer CLI: {ICTOOL_BIN}（需要 macOS + Xcode 26/27）"
        )
    cmd = [
        str(ICTOOL_BIN),
        str(APP_ICON_BUNDLE),
        "--export-image",
        "--output-file",
        str(output_path),
        "--platform",
        platform,
        "--rendition",
        rendition,
        "--width",
        "512",
        "--height",
        "512",
        "--scale",
        "2",
        "--design-generation",
        str(design_generation),
    ]
    if tint_color is not None:
        cmd.extend(["--tint-color", f"{tint_color:.2f}"])
    if tint_strength is not None:
        cmd.extend(["--tint-strength", f"{tint_strength:.2f}"])
    run_cmd(cmd)
    return Image.open(output_path).convert("RGBA")


def make_vertical_gradient(
    size: int, top_rgb: tuple[int, int, int], bottom_rgb: tuple[int, int, int]
) -> Image.Image:
    img = Image.new("RGB", (size, size))
    pixels = img.load()
    denom = max(1, size - 1)
    for y in range(size):
        t = y / denom
        r = round(top_rgb[0] + (bottom_rgb[0] - top_rgb[0]) * t)
        g = round(top_rgb[1] + (bottom_rgb[1] - top_rgb[1]) * t)
        b = round(top_rgb[2] + (bottom_rgb[2] - top_rgb[2]) * t)
        for x in range(size):
            pixels[x, y] = (r, g, b)
    return img


def flatten_opaque_ios(
    rgba: Image.Image, top_rgb: tuple[int, int, int], bottom_rgb: tuple[int, int, int]
) -> Image.Image:
    """将 ictool 导出的圆角图展平到同色深邃渐变背景上，输出严格无 Alpha 的 iOS RGB PNG。"""
    base = make_vertical_gradient(rgba.width, top_rgb, bottom_rgb).convert("RGBA")
    composed = Image.alpha_composite(base, rgba)
    return composed.convert("RGB")


def make_ios_tinted_grayscale(ictool_tinted: Image.Image) -> Image.Image:
    """为 iOS 18/26/27 AppIcon Tinted 槽位生成高对比度纯灰阶不透明 RGB 图像。"""
    flat = flatten_opaque_ios(ictool_tinted, (20, 22, 28), (9, 10, 14))
    gray = flat.convert("L")
    # 轻微拉伸亮部动态范围，确保在任意系统主屏幕染色下双单元环仍保持锐利层次
    gray = ImageEnhance.Contrast(gray).enhance(1.18)
    gray = ImageEnhance.Brightness(gray).enhance(1.06)
    return gray.convert("RGB")


def render_svg_bytes(svg_markup: str, width: int, height: int) -> Image.Image:
    png_bytes = resvg_py.svg_to_bytes(svg_string=svg_markup, width=width, height=height)
    from io import BytesIO

    return Image.open(BytesIO(png_bytes)).convert("RGBA")


def build_macos_dock_canvas(squircle_1024: Image.Image) -> Image.Image:
    """按 Apple macOS HIG 规范将 1024px 图标缩放至 824px 光学尺寸并叠加柔和 Dock 阴影。"""
    canvas_size = 1024
    inset_size = 824
    offset = (canvas_size - inset_size) // 2

    scaled = squircle_1024.resize((inset_size, inset_size), Image.Resampling.LANCZOS)
    alpha = scaled.getchannel("A")

    shadow_layer = Image.new("RGBA", (canvas_size, canvas_size), (0, 0, 0, 0))
    shadow_alpha = Image.new("L", (canvas_size, canvas_size), 0)
    shadow_alpha.paste(alpha, (offset, offset + 12))
    shadow_alpha = shadow_alpha.filter(ImageFilter.GaussianBlur(radius=18))
    shadow_alpha = shadow_alpha.point(lambda a: round(a * 0.30))
    shadow_layer.putalpha(shadow_alpha)

    out = Image.new("RGBA", (canvas_size, canvas_size), (0, 0, 0, 0))
    out = Image.alpha_composite(out, shadow_layer)
    fg = Image.new("RGBA", (canvas_size, canvas_size), (0, 0, 0, 0))
    fg.paste(scaled, (offset, offset))
    return Image.alpha_composite(out, fg)


def fit_centered_padding(rgba: Image.Image, target_size: int, fill_ratio: float) -> Image.Image:
    inner = max(1, round(target_size * fill_ratio))
    resized = rgba.resize((inner, inner), Image.Resampling.LANCZOS)
    canvas = Image.new("RGBA", (target_size, target_size), (0, 0, 0, 0))
    pos = (target_size - inner) // 2
    canvas.paste(resized, (pos, pos), resized)
    return canvas


def build_android_foreground_svg() -> str:
    """组合与 MM3A-AppIcon.icon 完全同源的透明底声学单元前景（严格缩放至 60dp 安全盒）。"""
    # 组合与 MM3A-AppIcon.icon 完全同源的透明底对称声学单元前景（严格缩放至 60dp 安全盒）
    scale = ANDROID_FOREGROUND_SCALE
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024" fill="none">
  <defs>
    <linearGradient id="tweeterConcaveRim" x1="512" y1="122" x2="512" y2="314" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#000000" stop-opacity="0.88" />
      <stop offset="50%" stop-color="#334155" stop-opacity="0.12" />
      <stop offset="100%" stop-color="#e2e8f0" stop-opacity="0.22" />
    </linearGradient>
    <linearGradient id="wooferConcaveRim" x1="512" y1="330" x2="512" y2="810" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#000000" stop-opacity="0.90" />
      <stop offset="48%" stop-color="#334155" stop-opacity="0.10" />
      <stop offset="100%" stop-color="#e2e8f0" stop-opacity="0.20" />
    </linearGradient>
    <radialGradient id="tweeterDish" cx="512" cy="232" r="102" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#04050a" />
      <stop offset="68%" stop-color="#0b0f1a" />
      <stop offset="92%" stop-color="#171f31" />
      <stop offset="100%" stop-color="#090c14" />
    </radialGradient>
    <radialGradient id="tweeterDome" cx="502" cy="204" r="56" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#323d56" />
      <stop offset="34%" stop-color="#1b2234" />
      <stop offset="72%" stop-color="#0c101a" />
      <stop offset="100%" stop-color="#05070c" />
    </radialGradient>
    <radialGradient id="wooferWell" cx="512" cy="588" r="248" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#030409" />
      <stop offset="84%" stop-color="#080b13" />
      <stop offset="96%" stop-color="#141b2a" />
      <stop offset="100%" stop-color="#080b13" />
    </radialGradient>
    <radialGradient id="rubberSurround" cx="512" cy="570" r="199" gradientUnits="userSpaceOnUse">
      <stop offset="78%" stop-color="#04060b" />
      <stop offset="85%" stop-color="#131927" />
      <stop offset="90%" stop-color="#222c42" />
      <stop offset="95%" stop-color="#0e121e" />
      <stop offset="100%" stop-color="#03050a" />
    </radialGradient>
    <radialGradient id="wooferCone" cx="500" cy="540" r="192" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#06080f" />
      <stop offset="34%" stop-color="#121827" />
      <stop offset="68%" stop-color="#1f283d" />
      <stop offset="88%" stop-color="#111624" />
      <stop offset="100%" stop-color="#05070d" />
    </radialGradient>
    <radialGradient id="phasePlug" cx="498" cy="544" r="92" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#374463" />
      <stop offset="30%" stop-color="#1c2437" />
      <stop offset="68%" stop-color="#0d111c" />
      <stop offset="100%" stop-color="#05070c" />
    </radialGradient>
    <radialGradient id="lightbarGlow" cx="512" cy="874" r="164" gradientTransform="translate(512 874) scale(1 0.34) translate(-512 -874)" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#38bdf8" stop-opacity="0.34" />
      <stop offset="48%" stop-color="#0ea5e9" stop-opacity="0.10" />
      <stop offset="100%" stop-color="#0284c7" stop-opacity="0" />
    </radialGradient>
    <linearGradient id="tweeterTitanium" x1="478" y1="146" x2="546" y2="290" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#ffffff" />
      <stop offset="22%" stop-color="#e4ebf7" />
      <stop offset="56%" stop-color="#9caac2" />
      <stop offset="82%" stop-color="#bac6db" />
      <stop offset="100%" stop-color="#7c8aa6" />
    </linearGradient>
    <linearGradient id="wooferTitanium" x1="416" y1="346" x2="608" y2="794" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#ffffff" />
      <stop offset="20%" stop-color="#e6edf8" />
      <stop offset="52%" stop-color="#a2b0c8" />
      <stop offset="78%" stop-color="#c3cfe3" />
      <stop offset="100%" stop-color="#7c8aa6" />
    </linearGradient>
    <linearGradient id="champagneGold" x1="464" y1="468" x2="560" y2="672" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#fef3c7" />
      <stop offset="22%" stop-color="#f6cc7a" />
      <stop offset="54%" stop-color="#d28931" />
      <stop offset="80%" stop-color="#9e5318" />
      <stop offset="100%" stop-color="#cc822d" />
    </linearGradient>
    <linearGradient id="lightbarBody" x1="428" y1="874" x2="596" y2="874" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#0ea5e9" />
      <stop offset="22%" stop-color="#38bdf8" />
      <stop offset="50%" stop-color="#bae6fd" />
      <stop offset="78%" stop-color="#38bdf8" />
      <stop offset="100%" stop-color="#0ea5e9" />
    </linearGradient>
  </defs>
  <g transform="translate(512 512) scale({scale:.4f}) translate(-512 -506)">
    <!-- Tweeter waveguide dish & silk dome -->
    <circle cx="512" cy="218" r="96" fill="url(#tweeterDish)" />
    <circle cx="512" cy="218" r="96" stroke="url(#tweeterConcaveRim)" stroke-width="3" />
    <circle cx="512" cy="218" r="84" stroke="#94a3b8" stroke-opacity="0.12" stroke-width="1.8" />
    <circle cx="512" cy="218" r="56" fill="#04060b" />
    <circle cx="512" cy="218" r="46" fill="url(#tweeterDome)" />
    <path d="M 482 204 A 34 34 0 0 1 542 204" stroke="#cbd5e1" stroke-opacity="0.22" stroke-width="2.8" stroke-linecap="round" />

    <!-- Mid-woofer CNC cavity, surround, sculpted cone & phase plug -->
    <circle cx="512" cy="570" r="240" fill="url(#wooferWell)" />
    <circle cx="512" cy="570" r="240" stroke="url(#wooferConcaveRim)" stroke-width="3.5" />
    <circle cx="512" cy="570" r="199" fill="url(#rubberSurround)" />
    <circle cx="512" cy="570" r="165" fill="url(#wooferCone)" />
    <circle cx="512" cy="570" r="153" stroke="#cbd5e1" stroke-opacity="0.10" stroke-width="1.8" />
    <circle cx="512" cy="570" r="138" stroke="#cbd5e1" stroke-opacity="0.12" stroke-width="1.8" />
    <circle cx="512" cy="570" r="123" stroke="#cbd5e1" stroke-opacity="0.11" stroke-width="1.8" />
    <circle cx="512" cy="570" r="79" fill="url(#phasePlug)" />
    <path d="M 464 544 A 56 56 0 0 1 560 544" stroke="#e2e8f0" stroke-opacity="0.24" stroke-width="3.6" stroke-linecap="round" />

    <!-- Bottom status micro-lightbar recessed slot & soft glow -->
    <ellipse cx="512" cy="874" rx="164" ry="52" fill="url(#lightbarGlow)" />
    <rect x="416" y="858" width="192" height="32" rx="16" fill="#04060c" fill-opacity="0.94" stroke="#94a3b8" stroke-opacity="0.20" stroke-width="2.5" />

    <!-- CNC Titanium tweeter bezel -->
    <path
      fill-rule="evenodd"
      d="M 512 146 A 72 72 0 1 0 512 290 A 72 72 0 1 0 512 146 Z M 512 163 A 55 55 0 1 1 512 273 A 55 55 0 1 1 512 163 Z"
      fill="url(#tweeterTitanium)"
    />
    <!-- CNC Titanium woofer bezel -->
    <path
      fill-rule="evenodd"
      d="M 512 346 A 224 224 0 1 0 512 794 A 224 224 0 1 0 512 346 Z M 512 372 A 198 198 0 1 1 512 768 A 198 198 0 1 1 512 372 Z"
      fill="url(#wooferTitanium)"
    />
    <!-- Brushed champagne-gold voice-coil phase ring -->
    <path
      fill-rule="evenodd"
      d="M 512 468 A 102 102 0 1 0 512 672 A 102 102 0 1 0 512 468 Z M 512 492 A 78 78 0 1 1 512 648 A 78 78 0 1 1 512 492 Z"
      fill="url(#champagneGold)"
    />
    <!-- Luminous ice-cyan status micro-lightbar -->
    <rect x="428" y="864" width="168" height="20" rx="10" fill="url(#lightbarBody)" />
    <rect x="450" y="868" width="124" height="4.5" rx="2.25" fill="#f0f9ff" fill-opacity="0.72" />
  </g>
</svg>
"""


def build_android_background_svg() -> str:
    return """<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024" fill="none">
  <defs>
    <linearGradient id="bgGrad" x1="512" y1="0" x2="512" y2="1024" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#1a2030" />
      <stop offset="100%" stop-color="#090c14" />
    </linearGradient>
    <radialGradient id="topSheen" cx="512" cy="200" r="620" gradientUnits="userSpaceOnUse">
      <stop offset="0%" stop-color="#3b4d78" stop-opacity="0.34" />
      <stop offset="52%" stop-color="#1d263d" stop-opacity="0.14" />
      <stop offset="100%" stop-color="#090c14" stop-opacity="0" />
    </radialGradient>
  </defs>
  <rect width="1024" height="1024" fill="url(#bgGrad)" />
  <rect width="1024" height="1024" fill="url(#topSheen)" />
</svg>
"""


def make_squircle_mask(size: int, exponent: float = 4.6) -> Image.Image:
    """生成高精超椭圆（HyperOS / Apple 风格 squircle）抗锯齿遮罩。"""
    ss = 2
    hi = size * ss
    mask = Image.new("L", (hi, hi), 0)
    pixels = mask.load()
    half = (hi - 1) / 2.0
    radius = half * 0.995
    inv_r = 1.0 / radius
    for y in range(hi):
        ny = abs((y - half) * inv_r)
        py = ny**exponent
        for x in range(hi):
            nx = abs((x - half) * inv_r)
            v = (nx**exponent + py) ** (1.0 / exponent)
            if v <= 0.985:
                pixels[x, y] = 255
            elif v < 1.005:
                pixels[x, y] = round((1.005 - v) / 0.020 * 255)
    return mask.resize((size, size), Image.Resampling.LANCZOS)


def make_circle_mask(size: int) -> Image.Image:
    ss = 4
    hi = size * ss
    mask = Image.new("L", (hi, hi), 0)
    draw = ImageDraw.Draw(mask)
    draw.ellipse((0, 0, hi - 1, hi - 1), fill=255)
    return mask.resize((size, size), Image.Resampling.LANCZOS)


def generate_desktop_icons(macos_default: Image.Image, tmp_dir: Path) -> None:
    TAURI_ICONS_DIR.mkdir(parents=True, exist_ok=True)

    # 1. macOS icon.icns（严格 Apple HIG 824/1024 光学留白 + 柔和 Dock 阴影）
    dock_master = build_macos_dock_canvas(macos_default)
    iconset_dir = tmp_dir / "MM3A-AppIcon.iconset"
    iconset_dir.mkdir(parents=True, exist_ok=True)
    icns_entries = [
        ("icon_16x16.png", 16),
        ("icon_16x16@2x.png", 32),
        ("icon_32x32.png", 32),
        ("icon_32x32@2x.png", 64),
        ("icon_128x128.png", 128),
        ("icon_128x128@2x.png", 256),
        ("icon_256x256.png", 256),
        ("icon_256x256@2x.png", 512),
        ("icon_512x512.png", 512),
        ("icon_512x512@2x.png", 1024),
    ]
    for filename, px in icns_entries:
        resized = dock_master.resize((px, px), Image.Resampling.LANCZOS)
        resized.save(iconset_dir / filename, format="PNG", optimize=True)

    run_cmd(
        [
            "iconutil",
            "-c",
            "icns",
            "-o",
            str(TAURI_ICONS_DIR / "icon.icns"),
            str(iconset_dir),
        ]
    )

    # 2. 跨平台 PNG（Linux / Windows / Tauri 通用窗口与包图标，保持 92% 紧致光学比例）
    desktop_png_master = fit_centered_padding(macos_default, 1024, 0.92)
    for filename, px in [
        ("icon.png", 1024),
        ("128x128@2x.png", 256),
        ("128x128.png", 128),
        ("32x32.png", 32),
    ]:
        desktop_png_master.resize((px, px), Image.Resampling.LANCZOS).save(
            TAURI_ICONS_DIR / filename, format="PNG", optimize=True
        )

    # 3. Windows 多分辨率 icon.ico（16..256）
    ico_master = fit_centered_padding(macos_default, 256, 0.94)
    ico_master.save(
        TAURI_ICONS_DIR / "icon.ico",
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )

    # 4. Windows / Linux 彩色托盘图标（64×64 RGBA）
    tray_color = fit_centered_padding(macos_default, 64, 0.94)
    tray_color.save(TAURI_ICONS_DIR / "tray-icon.png", format="PNG", optimize=True)

    # 5. macOS 菜单栏纯黑单色模板图标（44×44 @2x = 22×22 pt，严格零彩色仅 Alpha）
    tray_tpl_img = render_svg_bytes(TRAY_TEMPLATE_SVG.read_text(encoding="utf-8"), 44, 44)
    # 强制净化 RGB 通道为绝对纯黑 #000000，仅保留精准抗锯齿 Alpha
    alpha_ch = tray_tpl_img.getchannel("A")
    pure_black = Image.new("L", tray_tpl_img.size, 0)
    clean_template = Image.merge("RGBA", (pure_black, pure_black, pure_black, alpha_ch))
    clean_template.save(TAURI_ICONS_DIR / "tray-icon-macos-template.png", format="PNG", optimize=True)


def generate_ios_icons(
    ios_default_raw: Image.Image,
    ios_dark_raw: Image.Image,
    ios_tinted_raw: Image.Image,
) -> None:
    IOS_APPICON_DIR.mkdir(parents=True, exist_ok=True)

    # 100% 不透明 RGB 主图（App Store / Xcode 强制零 Alpha 通道校验）
    ios_default = flatten_opaque_ios(ios_default_raw, (26, 32, 48), (9, 12, 20))
    ios_dark = flatten_opaque_ios(ios_dark_raw, (17, 21, 32), (5, 7, 12))
    ios_tinted = make_ios_tinted_grayscale(ios_tinted_raw)

    assert ios_default.mode == "RGB", "iOS Default 图标必须无 Alpha 通道"
    assert ios_dark.mode == "RGB", "iOS Dark 图标必须无 Alpha 通道"
    assert ios_tinted.mode == "RGB", "iOS Tinted 图标必须无 Alpha 通道"

    # 1024×1024 现代 iOS 18/26/27 三态变体
    ios_default.save(IOS_APPICON_DIR / "AppIcon-512@2x.png", format="PNG", optimize=True)
    ios_dark.save(IOS_APPICON_DIR / "AppIcon-512@2x-dark.png", format="PNG", optimize=True)
    ios_tinted.save(IOS_APPICON_DIR / "AppIcon-512@2x-tinted.png", format="PNG", optimize=True)

    # 全量遗留尺寸矩阵（兼容 iOS 15+ 与历史 Asset Catalog 校验）
    legacy_sizes: dict[str, int] = {
        "AppIcon-20x20@1x.png": 20,
        "AppIcon-20x20@2x.png": 40,
        "AppIcon-20x20@2x-1.png": 40,
        "AppIcon-20x20@3x.png": 60,
        "AppIcon-29x29@1x.png": 29,
        "AppIcon-29x29@2x.png": 58,
        "AppIcon-29x29@2x-1.png": 58,
        "AppIcon-29x29@3x.png": 87,
        "AppIcon-40x40@1x.png": 40,
        "AppIcon-40x40@2x.png": 80,
        "AppIcon-40x40@2x-1.png": 80,
        "AppIcon-40x40@3x.png": 120,
        "AppIcon-60x60@2x.png": 120,
        "AppIcon-60x60@3x.png": 180,
        "AppIcon-76x76@1x.png": 76,
        "AppIcon-76x76@2x.png": 152,
        "AppIcon-83.5x83.5@2x.png": 167,
    }
    for filename, px in legacy_sizes.items():
        resized = ios_default.resize((px, px), Image.Resampling.LANCZOS).convert("RGB")
        resized.save(IOS_APPICON_DIR / filename, format="PNG", optimize=True)

    # Contents.json：现代 iOS 18/26/27 Universal 1024×1024（Default / Dark / Tinted）+ 兼容矩阵
    contents = {
        "images": [
            {
                "filename": "AppIcon-512@2x.png",
                "idiom": "universal",
                "platform": "ios",
                "size": "1024x1024",
            },
            {
                "appearances": [{"appearance": "luminosity", "value": "dark"}],
                "filename": "AppIcon-512@2x-dark.png",
                "idiom": "universal",
                "platform": "ios",
                "size": "1024x1024",
            },
            {
                "appearances": [{"appearance": "luminosity", "value": "tinted"}],
                "filename": "AppIcon-512@2x-tinted.png",
                "idiom": "universal",
                "platform": "ios",
                "size": "1024x1024",
            },
            {
                "filename": "AppIcon-20x20@2x.png",
                "idiom": "iphone",
                "scale": "2x",
                "size": "20x20",
            },
            {
                "filename": "AppIcon-20x20@3x.png",
                "idiom": "iphone",
                "scale": "3x",
                "size": "20x20",
            },
            {
                "filename": "AppIcon-29x29@2x-1.png",
                "idiom": "iphone",
                "scale": "2x",
                "size": "29x29",
            },
            {
                "filename": "AppIcon-29x29@3x.png",
                "idiom": "iphone",
                "scale": "3x",
                "size": "29x29",
            },
            {
                "filename": "AppIcon-40x40@2x.png",
                "idiom": "iphone",
                "scale": "2x",
                "size": "40x40",
            },
            {
                "filename": "AppIcon-40x40@3x.png",
                "idiom": "iphone",
                "scale": "3x",
                "size": "40x40",
            },
            {
                "filename": "AppIcon-60x60@2x.png",
                "idiom": "iphone",
                "scale": "2x",
                "size": "60x60",
            },
            {
                "filename": "AppIcon-60x60@3x.png",
                "idiom": "iphone",
                "scale": "3x",
                "size": "60x60",
            },
            {
                "filename": "AppIcon-20x20@1x.png",
                "idiom": "ipad",
                "scale": "1x",
                "size": "20x20",
            },
            {
                "filename": "AppIcon-20x20@2x-1.png",
                "idiom": "ipad",
                "scale": "2x",
                "size": "20x20",
            },
            {
                "filename": "AppIcon-29x29@1x.png",
                "idiom": "ipad",
                "scale": "1x",
                "size": "29x29",
            },
            {
                "filename": "AppIcon-29x29@2x.png",
                "idiom": "ipad",
                "scale": "2x",
                "size": "29x29",
            },
            {
                "filename": "AppIcon-40x40@1x.png",
                "idiom": "ipad",
                "scale": "1x",
                "size": "40x40",
            },
            {
                "filename": "AppIcon-40x40@2x-1.png",
                "idiom": "ipad",
                "scale": "2x",
                "size": "40x40",
            },
            {
                "filename": "AppIcon-76x76@1x.png",
                "idiom": "ipad",
                "scale": "1x",
                "size": "76x76",
            },
            {
                "filename": "AppIcon-76x76@2x.png",
                "idiom": "ipad",
                "scale": "2x",
                "size": "76x76",
            },
            {
                "filename": "AppIcon-83.5x83.5@2x.png",
                "idiom": "ipad",
                "scale": "2x",
                "size": "83.5x83.5",
            },
        ],
        "info": {
            "author": "xcode",
            "version": 1,
        },
    }
    (IOS_APPICON_DIR / "Contents.json").write_text(
        json.dumps(contents, indent=2) + "\n", encoding="utf-8"
    )


def generate_android_icons() -> tuple[Image.Image, Image.Image]:
    drawable_dir = ANDROID_RES_DIR / "drawable"
    anydpi_dir = ANDROID_RES_DIR / "mipmap-anydpi-v26"
    values_dir = ANDROID_RES_DIR / "values"
    drawable_dir.mkdir(parents=True, exist_ok=True)
    anydpi_dir.mkdir(parents=True, exist_ok=True)
    values_dir.mkdir(parents=True, exist_ok=True)

    # 1. 全出血深邃声学曜石渐变背景 VectorDrawable（108dp × 108dp）
    bg_xml = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    xmlns:aapt="http://schemas.android.com/aapt"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
    <path android:pathData="M0,0h108v108h-108z">
        <aapt:attr name="android:fillColor">
            <gradient
                android:startX="54"
                android:startY="0"
                android:endX="54"
                android:endY="108"
                android:type="linear">
                <item android:offset="0.0" android:color="#FF1A2030" />
                <item android:offset="1.0" android:color="#FF090C14" />
            </gradient>
        </aapt:attr>
    </path>
    <path android:pathData="M0,0h108v108h-108z">
        <aapt:attr name="android:fillColor">
            <gradient
                android:centerX="54"
                android:centerY="21"
                android:gradientRadius="65"
                android:type="radial">
                <item android:offset="0.0" android:color="#573B4D78" />
                <item android:offset="0.52" android:color="#241D263D" />
                <item android:offset="1.0" android:color="#00090C14" />
            </gradient>
        </aapt:attr>
    </path>
</vector>
"""
    (drawable_dir / "ic_launcher_background.xml").write_text(bg_xml, encoding="utf-8")

    # 保留兼容颜色值
    (values_dir / "ic_launcher_background.xml").write_text(
        """<?xml version="1.0" encoding="utf-8"?>
<resources>
    <color name="ic_launcher_background">#121622</color>
</resources>
""",
        encoding="utf-8",
    )

    # 2. Android 13–17 Material You 单色矢量层（100% 轴对称，严格位于中央 60dp 安全盒内，最大半径 29.79dp < 33dp）
    #    坐标与 assets/brand/mm3a-android-monochrome.svg 100% 同步
    mono_xml = """<?xml version="1.0" encoding="utf-8"?>
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp"
    android:height="108dp"
    android:viewportWidth="108"
    android:viewportHeight="108">
    <!-- Tweeter waveguide annulus: cx=54 cy=32.13 r=5.70 / 3.90 -->
    <path
        android:fillColor="#FFFFFFFF"
        android:fillType="evenOdd"
        android:pathData="M54,26.43 A5.70,5.70 0 1,0 54,37.83 A5.70,5.70 0 1,0 54,26.43 Z M54,28.23 A3.90,3.90 0 1,1 54,36.03 A3.90,3.90 0 1,1 54,28.23 Z" />
    <!-- Main mid-woofer surround annulus: cx=54 cy=58.86 r=17.15 / 14.80 -->
    <path
        android:fillColor="#FFFFFFFF"
        android:fillType="evenOdd"
        android:pathData="M54,41.71 A17.15,17.15 0 1,0 54,76.01 A17.15,17.15 0 1,0 54,41.71 Z M54,44.06 A14.80,14.80 0 1,1 54,73.66 A14.80,14.80 0 1,1 54,44.06 Z" />
    <!-- Voice-coil phase ring annulus: cx=54 cy=58.86 r=7.85 / 5.70 -->
    <path
        android:fillColor="#FFFFFFFF"
        android:fillType="evenOdd"
        android:pathData="M54,51.01 A7.85,7.85 0 1,0 54,66.71 A7.85,7.85 0 1,0 54,51.01 Z M54,53.16 A5.70,5.70 0 1,1 54,64.56 A5.70,5.70 0 1,1 54,53.16 Z" />
    <!-- Centered bottom status micro-lightbar capsule: x=47.2..60.8 y=80.90..83.00 rx=1.05 -->
    <path
        android:fillColor="#FFFFFFFF"
        android:pathData="M48.25,80.90 H59.75 A1.05,1.05 0 0,1 59.75,83.00 H48.25 A1.05,1.05 0 0,1 48.25,80.90 Z" />
</vector>
"""
    (drawable_dir / "ic_launcher_monochrome.xml").write_text(mono_xml, encoding="utf-8")

    # 3. adaptive-icon 清单（含 <background> / <foreground> / <monochrome>）
    adaptive_xml = """<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@drawable/ic_launcher_background" />
    <foreground android:drawable="@mipmap/ic_launcher_foreground" />
    <monochrome android:drawable="@drawable/ic_launcher_monochrome" />
</adaptive-icon>
"""
    (anydpi_dir / "ic_launcher.xml").write_text(adaptive_xml, encoding="utf-8")
    (anydpi_dir / "ic_launcher_round.xml").write_text(adaptive_xml, encoding="utf-8")

    # 4. 渲染 1024px 超采样自适应前景 & 全出血背景，确保多密度 mipmap 边缘零锯齿
    fg_master = render_svg_bytes(build_android_foreground_svg(), 1024, 1024)
    bg_master = render_svg_bytes(build_android_background_svg(), 1024, 1024)
    # 校验前景非透明实心内容（alpha >= 200）严格位于 66dp 安全圆内部
    _verify_android_safe_zone(fg_master)

    # 合成完整自适应图（取 72/108 中央视窗以生成遗留桌面图标）
    full_adaptive = Image.alpha_composite(bg_master, fg_master)
    crop_margin = round(1024 * (18.0 / 108.0))
    legacy_crop = full_adaptive.crop(
        (crop_margin, crop_margin, 1024 - crop_margin, 1024 - crop_margin)
    )

    squircle_mask_512 = make_squircle_mask(512)
    circle_mask_512 = make_circle_mask(512)
    legacy_512 = legacy_crop.resize((512, 512), Image.Resampling.LANCZOS)

    legacy_sq = legacy_512.copy()
    legacy_sq.putalpha(squircle_mask_512)
    legacy_sq_padded = fit_centered_padding(legacy_sq, 512, 0.90)

    legacy_rd = legacy_512.copy()
    legacy_rd.putalpha(circle_mask_512)
    legacy_rd_padded = fit_centered_padding(legacy_rd, 512, 0.92)

    densities = [
        ("mipmap-mdpi", 108, 48),
        ("mipmap-hdpi", 162, 72),
        ("mipmap-xhdpi", 216, 96),
        ("mipmap-xxhdpi", 324, 144),
        ("mipmap-xxxhdpi", 432, 192),
    ]
    for folder, fg_px, legacy_px in densities:
        out_dir = ANDROID_RES_DIR / folder
        out_dir.mkdir(parents=True, exist_ok=True)
        fg_master.resize((fg_px, fg_px), Image.Resampling.LANCZOS).save(
            out_dir / "ic_launcher_foreground.png", format="PNG", optimize=True
        )
        legacy_sq_padded.resize((legacy_px, legacy_px), Image.Resampling.LANCZOS).save(
            out_dir / "ic_launcher.png", format="PNG", optimize=True
        )
        legacy_rd_padded.resize((legacy_px, legacy_px), Image.Resampling.LANCZOS).save(
            out_dir / "ic_launcher_round.png", format="PNG", optimize=True
        )

    return fg_master, full_adaptive


def _verify_android_safe_zone(fg_1024: Image.Image) -> None:
    """断言前景所有实心图形像素均严格位于 Android 66dp/108dp（61.1%）安全圆内。"""
    alpha = fg_1024.getchannel("A")
    pixels = alpha.load()
    cx = cy = 512.0
    max_r = 0.0
    for y in range(1024):
        for x in range(1024):
            # 排除极淡的外圈环境光晕（alpha < 128），检验实体机械结构与 LED 边界
            if pixels[x, y] >= 128:
                r = math.hypot(x - cx, y - cy)
                if r > max_r:
                    max_r = r
    max_dp = max_r / 1024.0 * 108.0
    if max_dp > 31.5:
        raise AssertionError(
            f"Android 前景实体超出 63dp 保守安全圈！实测最大半径 {max_dp:.2f}dp（安全上限 33.0dp）"
        )
    print(f"[check] Android 自适应前景实心最大半径: {max_dp:.2f}dp / 33.00dp（直径 {max_dp * 2:.2f}dp <= 66dp）OK")


def verify_actool_compilation(tmp_dir: Path) -> None:
    """使用 Xcode actool 分别验证 MM3A-AppIcon.icon 与 iOS Assets.xcassets 零告警编译。"""
    if shutil.which("xcrun") is None:
        return

    for label, target_args, src in [
        (
            "MM3A-AppIcon.icon (macOS)",
            [
                "--app-icon",
                "MM3A-AppIcon",
                "--include-all-app-icons",
                "--target-device",
                "mac",
                "--minimum-deployment-target",
                "14.0",
                "--platform",
                "macosx",
            ],
            APP_ICON_BUNDLE,
        ),
        (
            "Assets.xcassets (iOS)",
            [
                "--app-icon",
                "AppIcon",
                "--target-device",
                "iphone",
                "--target-device",
                "ipad",
                "--minimum-deployment-target",
                "15.0",
                "--platform",
                "iphoneos",
            ],
            IOS_APPICON_DIR.parent,
        ),
    ]:
        out_dir = tmp_dir / f"actool-{label.split()[0]}"
        out_dir.mkdir(parents=True, exist_ok=True)
        plist_path = tmp_dir / f"partial-{label.split()[0]}.plist"
        proc = run_cmd(
            [
                "xcrun",
                "actool",
                str(src),
                "--compile",
                str(out_dir),
                "--output-format",
                "human-readable-text",
                "--notices",
                "--warnings",
                "--errors",
                "--output-partial-info-plist",
                str(plist_path),
                "--enable-on-demand-resources",
                "NO",
                "--development-region",
                "en",
                *target_args,
            ]
        )
        if "warning:" in proc.stdout or "error:" in proc.stdout:
            raise RuntimeError(f"actool 校验 {label} 存在告警/错误:\n{proc.stdout}")
        print(f"[check] actool 编译 {label} 零错误零告警 OK")


def write_qa_previews(
    preview_dir: Path,
    *,
    macos_default: Image.Image,
    macos_dark: Image.Image,
    ios_default_raw: Image.Image,
    ios_dark_raw: Image.Image,
    ios_tinted_raw: Image.Image,
    android_fg: Image.Image,
    android_full: Image.Image,
) -> None:
    preview_dir.mkdir(parents=True, exist_ok=True)

    # 1. Apple macOS / iOS 渲染预览
    macos_default.save(preview_dir / "macos-default.png")
    macos_dark.save(preview_dir / "macos-dark.png")
    flatten_opaque_ios(ios_default_raw, (26, 32, 48), (9, 12, 20)).save(
        preview_dir / "ios-default-opaque.png"
    )
    flatten_opaque_ios(ios_dark_raw, (17, 21, 32), (5, 7, 12)).save(
        preview_dir / "ios-dark-opaque.png"
    )
    make_ios_tinted_grayscale(ios_tinted_raw).save(preview_dir / "ios-tinted-grayscale.png")

    # 2. Android HyperOS Squircle / Pixel Circle / Safe-Zone Diagnostic / Material You Monochrome 综合对比板
    crop_margin = round(1024 * (18.0 / 108.0))
    viewport = android_full.crop((crop_margin, crop_margin, 1024 - crop_margin, 1024 - crop_margin))
    tile = 320
    vp_tile = viewport.resize((tile, tile), Image.Resampling.LANCZOS)

    squircle_img = vp_tile.copy()
    squircle_img.putalpha(make_squircle_mask(tile, exponent=4.6))

    circle_img = vp_tile.copy()
    circle_img.putalpha(make_circle_mask(tile))

    # Material You 主题染色模拟（HyperOS / Android 17 动态取色）
    mono_svg = render_svg_bytes(ANDROID_MONO_SVG.read_text(encoding="utf-8"), 1024, 1024)
    mono_vp = mono_svg.crop((crop_margin, crop_margin, 1024 - crop_margin, 1024 - crop_margin)).resize(
        (tile, tile), Image.Resampling.LANCZOS
    )
    mono_alpha = mono_vp.getchannel("A")
    my_bg = Image.new("RGBA", (tile, tile), (30, 41, 59, 255))
    my_fg = Image.new("RGBA", (tile, tile), (186, 230, 253, 255))
    my_fg.putalpha(mono_alpha)
    my_composed = Image.alpha_composite(my_bg, my_fg)
    my_composed.putalpha(make_squircle_mask(tile, exponent=4.6))

    # 108dp 原始画布 + 66dp 安全圆（绿色）+ 60dp 目标盒（青色）+ 72dp 视窗框（琥珀色）
    diag = android_full.resize((tile, tile), Image.Resampling.LANCZOS)
    diag_draw = ImageDraw.Draw(diag)
    c = tile / 2.0
    r72 = tile * (36.0 / 108.0)
    r66 = tile * (33.0 / 108.0)
    r60 = tile * (30.0 / 108.0)
    diag_draw.rectangle((c - r72, c - r72, c + r72, c + r72), outline=(245, 158, 11, 220), width=2)
    diag_draw.ellipse((c - r66, c - r66, c + r66, c + r66), outline=(34, 197, 94, 240), width=2)
    diag_draw.ellipse((c - r60, c - r60, c + r60, c + r60), outline=(56, 189, 248, 220), width=2)

    board = Image.new("RGBA", (tile * 4 + 100, tile + 96), (24, 26, 32, 255))
    for idx, im in enumerate([diag, squircle_img, circle_img, my_composed]):
        board.alpha_composite(im, (20 + idx * (tile + 20), 48))
    board.save(preview_dir / "android-adaptive-qa-board.png")

    # 3. macOS 菜单栏模板图标真机模拟板（浅色/深色菜单栏 + 4x 放大）
    tpl = Image.open(TAURI_ICONS_DIR / "tray-icon-macos-template.png").convert("RGBA")
    tpl_alpha = tpl.getchannel("A")
    white_tpl = Image.merge(
        "RGBA",
        (
            Image.new("L", tpl.size, 255),
            Image.new("L", tpl.size, 255),
            Image.new("L", tpl.size, 255),
            tpl_alpha,
        ),
    )
    tray_board = Image.new("RGBA", (560, 220), (32, 34, 40, 255))
    draw = ImageDraw.Draw(tray_board)
    # 模拟浅色 macOS 菜单栏
    draw.rounded_rectangle((20, 24, 260, 88), radius=14, fill=(238, 241, 247, 255))
    tray_board.alpha_composite(tpl, (48, 34))
    tray_board.alpha_composite(tpl.resize((22, 22), Image.Resampling.LANCZOS), (120, 45))
    # 模拟深色 macOS 菜单栏
    draw.rounded_rectangle((20, 114, 260, 178), radius=14, fill=(22, 25, 34, 255))
    tray_board.alpha_composite(white_tpl, (48, 124))
    tray_board.alpha_composite(white_tpl.resize((22, 22), Image.Resampling.LANCZOS), (120, 135))
    # 4x 放大检视（浅底黑形 + 深底白形）
    draw.rounded_rectangle((290, 24, 412, 178), radius=14, fill=(242, 245, 250, 255))
    tray_board.alpha_composite(tpl.resize((110, 110), Image.Resampling.NEAREST), (296, 46))
    draw.rounded_rectangle((426, 24, 548, 178), radius=14, fill=(18, 21, 30, 255))
    tray_board.alpha_composite(white_tpl.resize((110, 110), Image.Resampling.NEAREST), (432, 46))
    tray_board.save(preview_dir / "macos-tray-template-qa.png")


def main() -> int:
    parser = argparse.ArgumentParser(description="生成 MM3A Studio 全平台品牌与图标资源")
    parser.add_argument(
        "--preview-dir",
        type=Path,
        default=None,
        help="可选：将各平台仿真视觉质检预览图输出到指定临时目录（绝不写入仓库）",
    )
    parser.add_argument(
        "--skip-actool-check",
        action="store_true",
        help="跳过 Xcode actool 编译校验",
    )
    args = parser.parse_args()

    with tempfile.TemporaryDirectory(prefix="mm3a-brand-") as tmp_str:
        tmp_dir = Path(tmp_str)
        print("[1/4] 使用 Xcode Icon Composer CLI (ictool --design-generation 27) 导出 Apple 母版...")
        macos_default = export_ictool_png(
            tmp_dir / "macos-default.png", platform="macOS", rendition="Default"
        )
        macos_dark = export_ictool_png(
            tmp_dir / "macos-dark.png", platform="macOS", rendition="Dark"
        )
        ios_default = export_ictool_png(
            tmp_dir / "ios-default.png", platform="iOS", rendition="Default"
        )
        ios_dark = export_ictool_png(
            tmp_dir / "ios-dark.png", platform="iOS", rendition="Dark"
        )
        ios_tinted = export_ictool_png(
            tmp_dir / "ios-tinted.png",
            platform="iOS",
            rendition="TintedDark",
            tint_color=0.56,
            tint_strength=0.65,
        )

        print("[2/4] 生成桌面端 Tauri 图标（macOS .icns / Windows .ico / Linux PNG / macOS 单色模板托盘）...")
        generate_desktop_icons(macos_default, tmp_dir)

        print("[3/4] 生成 iOS 18/26/27 AppIcon 集合（Default / Dark / Tinted 不透明 RGB）...")
        generate_ios_icons(ios_default, ios_dark, ios_tinted)

        print("[4/4] 生成 Android 17 自适应前景/背景/Material You 单色层与遗留密度兜底...")
        android_fg, android_full = generate_android_icons()

        if not args.skip_actool_check:
            verify_actool_compilation(tmp_dir)

        if args.preview_dir is not None:
            write_qa_previews(
                args.preview_dir,
                macos_default=macos_default,
                macos_dark=macos_dark,
                ios_default_raw=ios_default,
                ios_dark_raw=ios_dark,
                ios_tinted_raw=ios_tinted,
                android_fg=android_fg,
                android_full=android_full,
            )
            print(f"[qa] 视觉质检图已写入: {args.preview_dir}")

    print("[done] 全平台品牌与图标资源已从单一真相源确定性生成。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
