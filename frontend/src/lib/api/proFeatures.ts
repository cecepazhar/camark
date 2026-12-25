import { invoke } from '@tauri-apps/api/core';

// Commands of the private `camark-pro` plugin (docs/adr/0004-pro-extension-point.md). They exist
// only in the released app; a Community build rejects them.

export type CopilotAction = 'toc' | 'summary' | 'humanize' | 'table';

export const aiCopilotAction = (action: CopilotAction, selectedText: string) =>
  invoke<string>('plugin:camark-pro|ai_copilot_action', { action, selectedText });
