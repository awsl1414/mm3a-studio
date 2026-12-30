(() => {
  try {
    const raw = window.localStorage.getItem('mm3a-studio:boot-hint');
    const parsed = raw && raw.length <= 256 ? JSON.parse(raw) : null;
    const validThemes = new Set(['sakura-sky', 'starlight-monitor', 'vdsf-overdrive']);
    const validModes = new Set(['light', 'dark', 'system']);
    const validGlass = new Set(['off', 'frosted', 'liquid']);
    const validIntensity = new Set(['subtle', 'balanced', 'vivid']);

    const theme = parsed && validThemes.has(parsed.theme) ? parsed.theme : 'sakura-sky';
    const appearanceMode =
      parsed && validModes.has(parsed.appearanceMode) ? parsed.appearanceMode : 'system';
    const prefersDark =
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-color-scheme: dark)').matches;
    const scheme = appearanceMode === 'system' ? (prefersDark ? 'dark' : 'light') : appearanceMode;

    const root = document.documentElement;
    root.dataset.theme = theme;
    root.dataset.scheme = scheme;
    root.classList.toggle('dark', scheme === 'dark');
    root.style.colorScheme = scheme;

    if (parsed && validGlass.has(parsed.glassMode)) {
      root.dataset.glass = parsed.glassMode;
    }
    if (parsed && validIntensity.has(parsed.glassIntensity)) {
      root.dataset.glassIntensity = parsed.glassIntensity;
    }
  } catch {
    // 受限环境忽略首帧预对齐，交由应用入口模块完成水合。
  }
})();
