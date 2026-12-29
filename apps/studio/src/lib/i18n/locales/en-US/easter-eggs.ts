import type { Messages } from '../../types';

export const easterEggs = {
  secretQuotes: [
    'Lab Trivia #01: Inside MM3A firmware, PRE_GAIN actually steps in 1/60 dB increments rather than 0.1 dB.',
    'Lab Trivia #02: The catalog file labeled MM3A 1.2.2 is actually Qualcomm littlewhite — blocked cleanly by the 0xC6A3A868 gate!',
    'Lab Trivia #03: Dual ACM8625S runs a 2.5 kHz 4th-order active crossover; we never invert tweeter/woofer polarity alone.',
    'Lab Trivia #04: A 13-byte in-place patch restores UAC 1.0 Feature Unit ID=2 so macOS volume keys work with zero Flash wear.',
    'Lab Trivia #05: A 160-byte silent MP3 template hides in en_aux_mode.mp3 so late-night Bluetooth reconnects stay whisper quiet.',
    'Lab Trivia #06: Try typing Up Up Down Down Left Right Left Right B A outside an input box to wake VDSF Overdrive!',
  ] as const,
  moods: {
    calm: {
      badge: 'VDSF // STANDBY',
      expression: '✦ ‿ ✦',
      line: 'Acoustic path online. Which tuning curve are we listening to today?',
    },
    monitoring: {
      badge: 'PHASE // MONITOR',
      expression: '◉ ▽ ◉',
      line: 'Dual-cabinet phase and signal flow locked. Every detail in focus.',
    },
    tuning: {
      badge: 'PEQ // TUNING',
      expression: '✧ ᴗ ✧',
      line: '8-band PEQ ready. Headroom ducks automatically before committing filters.',
    },
    guarding_flash: {
      badge: 'GUARD // PROTECT',
      expression: '•̀ ᴗ •́',
      line: 'Stock 1.2.5 Flash wear guard active — zero reckless SPI NOR writes!',
    },
    ota_escort: {
      badge: 'OTA // ESCORT',
      expression: '◈ _ ◈',
      line: 'Keep AC power steady, unplug USB-C, and hold BLE >= 5s after 90 8B FF.',
    },
    night_owl: {
      badge: 'NIGHT // LOUNGE',
      expression: '☾ ᴗ ☾',
      line: 'Late night session — toggle LED blackout or equal-loudness to protect your ears.',
    },
    secret_overdrive: {
      badge: 'OVERDRIVE // ACTIVE',
      expression: '★ ▽ ★',
      line: 'Konami code verified! VDSF Overdrive spectrum is now illuminated.',
    },
  },
  greetings: {
    'april-fools': {
      badge: 'APR 1 SPECIAL',
      message: 'April Fools promise: we still refuse to misidentify your MM3A as UAC 2.0 or LHDC.',
    },
    '520-day': {
      badge: '520 SPECIAL',
      message: 'May every vocal you love bloom effortlessly across your nearfield soundstage.',
    },
    '1024-day': {
      badge: '1024 DEV DAY',
      message: 'Cheers to every engineer obsessing over bytes, registers and biquad filters.',
    },
    christmas: {
      badge: 'WINTER SPECIAL',
      message: 'Happy Holidays! Set the WS2812B LED to warm amber and spin a winter jazz album.',
    },
    'late-night': {
      badge: 'LATE NIGHT',
      message: 'Still listening past midnight? Keep levels gentle and rest your ears.',
    },
  },
  assistantSlot: {
    uploadTooltip: 'Import custom local artwork/avatar (stored locally only)',
    resetAvatarTooltip: 'Restore default Starlight Assistant icon',
    expandTooltip: 'Expand Acoustic Assistant',
    collapseTooltip: 'Switch to Pure Monitor Mode (hide assistant)',
    customAvatarAlt: 'Custom Acoustic Assistant avatar',
    defaultIconAriaLabel: 'Default Starlight Acoustic Assistant icon',
    pureMonitorCollapsedHint: 'Pure Monitor mode is active. Click the eye icon to restore.',
  },
  avatarErrors: {
    invalid_file_type: 'Please select a valid local image file (PNG / WebP / JPEG / SVG).',
    file_too_large: 'Please keep custom artwork/avatar files within 1.5 MB.',
    invalid_data_url: 'Only valid local PNG / WebP / JPEG / SVG data:image/ URLs are supported.',
    read_failed: 'Failed to read the local image file. Check permissions and try again.',
    storage_quota_exceeded: 'Local storage quota exceeded. Compress the image and try again.',
    storage_write_failed: 'Failed to persist local preference; avatar was not saved.',
  },
} satisfies Messages['easterEggs'];
