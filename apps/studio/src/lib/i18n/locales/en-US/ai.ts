export const ai = {
  settings: {
    title: 'Smart Companion & Acoustic Assistant',
    subtitle:
      'Connect a local model or compatible API for mascot dialogue, natural-language EQ suggestions, and status checks; falls back cleanly to the built-in offline rule engine when disabled or offline',
    enabledLabel: 'Enable External AI Model Service',
    enabledDesc:
      'When turned off, all smart features run on the built-in local rule engine with zero network traffic',
    presetLabel: 'Provider Presets',
    presetLocalBadge: 'Local',
    presetCloudBadge: 'Cloud',
    presets: {
      offline_rule: 'Offline Rule Engine',
      ollama: 'Ollama (Local)',
      lm_studio: 'LM Studio (Local)',
      openai: 'OpenAI',
      deepseek: 'DeepSeek',
      anthropic: 'Anthropic Claude',
      custom_openai: 'Custom OpenAI-Compatible',
    },
    baseUrlLabel: 'Base URL',
    baseUrlPlaceholder: 'Example: http://127.0.0.1:11434/v1',
    modelLabel: 'Model Name',
    modelPlaceholder: 'Example: qwen2.5:7b / gpt-4o-mini',
    timeoutLabel: 'Timeout (ms)',
    apiKeyLabel: 'API Key (Stored Locally with Restricted Permissions)',
    apiKeyPlaceholder: 'Enter a new key (leave blank for local models)',
    apiKeySavedPlaceholder: (mask: string) => `Saved key ${mask}; leave blank to keep current key`,
    apiKeySavedBadge: (mask: string) => `Saved ${mask}`,
    apiKeyNotSetBadge: 'No key set',
    clearApiKeyButton: 'Clear Key',
    saveButton: 'Save Settings',
    savingButton: 'Saving…',
    testButton: 'Test Connection',
    testingButton: 'Testing…',
    saveSuccessNotice: 'AI settings updated and saved locally',
    testSuccessTitle: 'Connection Verified',
    testSuccessDetail: (latencyMs: string, model: string) =>
      `Latency ${latencyMs} ms, model echo: ${model}`,
    testFailedTitle: 'Connection Check Failed',
    capabilitiesHeading: 'Capability Toggles',
    mascotChatTitle: 'Smart Mascot Dialogue & Pose Suggestions',
    mascotChatDesc:
      'Generate context-aware short lines for Mia based on time of day, input source, and tone',
    peqAssistantTitle: 'Natural-Language 8-Band PEQ Assistant',
    peqAssistantDesc:
      'Describe your target sound to generate a preview curve before deciding whether to apply it',
    diagnosticsTitle: 'Read-Only Status Diagnostics',
    diagnosticsDesc:
      'Provide calm troubleshooting steps from read-only acoustic and playback state',
    safetyNote:
      'Safety boundary: the assistant only produces read-only suggestions with safe negative headroom and never writes to speaker storage automatically.',
  },
  peqAssistant: {
    title: 'AI Acoustic PEQ Assistant',
    subtitle:
      'Describe how you want the speaker to sound, then preview the 8-band curve in the workbench before applying',
    expandButton: 'Open PEQ Assistant',
    collapseButton: 'Collapse',
    promptLabel: 'Sound Description or Refinement',
    promptPlaceholder:
      'Example: tighter bass, more forward vocals, smoother treble; or refine your current curve',
    quickTagsLabel: 'Quick Inspiration',
    quickTags: {
      vocal_forward: {
        label: 'Forward Vocals',
        prompt: 'Bring vocals forward with clearer presence and gently trim muddy low-mids',
      },
      smooth_listen: {
        label: 'Smooth & Relaxed',
        prompt: 'Soften sibilance and keep treble smooth for fatigue-free listening',
      },
      tight_bass: {
        label: 'Tighter Bass',
        prompt: 'Tighten bass response and reduce desktop resonance bloom',
      },
      cinema_ambience: {
        label: 'Cinema Ambience',
        prompt: 'Add deeper sub-bass extension and spacious ambience for movies',
      },
      airy_detail: {
        label: 'Airy Clarity',
        prompt: 'Lift upper-treble air and fine detail while keeping balance natural',
      },
      night_quiet: {
        label: 'Late-Night Quiet',
        prompt: 'Gentle low-volume contour for relaxed late-night listening',
      },
    },
    generateButton: 'Generate 8-Band Suggestion',
    generatingButton: 'Generating…',
    refineHint: 'Linked to your current workbench curve summary for iterative refinement',
    sourceRemoteBadge: 'Live AI Model',
    sourceOfflineBadge: 'Local Rule Engine',
    fallbackBannerTitle: 'Switched to Local Rule Engine',
    fallbackBannerPrefix:
      'The external model request did not succeed, so this suggestion was built by the local rule engine: ',
    preGainLabel: 'Safe Pre-Gain',
    bandCountLabel: (count: string) => `${count} bands`,
    tableHeaders: {
      band: 'Band',
      type: 'Filter',
      freq: 'Freq',
      gain: 'Gain',
      q: 'Q',
      purpose: 'Role',
    },
    loadPreviewButton: 'Load into Workbench Preview',
    clearSuggestionButton: 'Clear',
    previewLoadedNotice:
      'Loaded into workbench preview only; compare the curve before applying to your speaker',
    disabledNotice: 'The natural-language PEQ assistant is currently turned off in Settings.',
    emptyPromptError: 'Enter a sound description or pick one of the quick inspiration tags below.',
  },
  sources: {
    remote_llm: 'Live AI Model',
    local_rule_fallback: 'Local Rule Engine',
  },
} as const;
