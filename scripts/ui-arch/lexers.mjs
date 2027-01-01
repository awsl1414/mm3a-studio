/**
 * UI 架构守门员轻量词法剥离与 Svelte/HTML 区块扫描器（行号严格保持）。
 */

import { lineNumberAt } from './shared.mjs';

export function stripCssComments(css) {
  return css.replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, ' '));
}

export function stripHtmlComments(src) {
  return src.replace(/<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, ' '));
}

const REGEX_PRECEDING_KEYWORDS = new Set([
  'return',
  'case',
  'throw',
  'in',
  'of',
  'typeof',
  'void',
  'delete',
  'new',
  'else',
  'do',
  'yield',
  'await',
]);

function canStartRegexLiteral(src, slashIdx) {
  let k = slashIdx - 1;
  while (k >= 0 && /\s/.test(src[k])) k -= 1;
  if (k < 0) return true;
  const prev = src[k];
  if ('(,=:[!&|?;{}~+-*%^<>'.includes(prev)) return true;
  if (/[a-zA-Z0-9_$]/.test(prev)) {
    let start = k;
    while (start > 0 && /[a-zA-Z0-9_$]/.test(src[start - 1])) start -= 1;
    return REGEX_PRECEDING_KEYWORDS.has(src.slice(start, k + 1));
  }
  return false;
}

/**
 * 行号保持地剥离 JS/TS 注释；当 `stripLiterals` 为 true 时一并抹除字符串、正则与模板静态文本，
 * 同时保留模板 `${...}` 内部表达式代码。
 */
export function stripJsCommentsAndLiterals(src, { stripLiterals = true } = {}) {
  const out = [];
  const n = src.length;
  let i = 0;

  const emit = (ch) => {
    out.push(stripLiterals && ch !== '\n' ? ' ' : ch);
  };

  const scanQuoted = (quote) => {
    emit(quote);
    i += 1;
    while (i < n) {
      const c = src[i];
      if (c === '\\') {
        emit(c);
        if (i + 1 < n) emit(src[i + 1]);
        i += 2;
        continue;
      }
      emit(c);
      i += 1;
      if (c === quote) break;
    }
  };

  const scanLineComment = () => {
    while (i < n && src[i] !== '\n') {
      out.push(' ');
      i += 1;
    }
  };

  const scanBlockComment = () => {
    out.push(' ', ' ');
    i += 2;
    while (i < n && !(src[i] === '*' && src[i + 1] === '/')) {
      out.push(src[i] === '\n' ? '\n' : ' ');
      i += 1;
    }
    if (i < n) {
      out.push(' ', ' ');
      i += 2;
    }
  };

  const scanTemplate = () => {
    emit('`');
    i += 1;
    while (i < n) {
      const c = src[i];
      if (c === '\\') {
        emit(c);
        if (i + 1 < n) emit(src[i + 1]);
        i += 2;
        continue;
      }
      if (c === '$' && src[i + 1] === '{') {
        emit('$');
        emit('{');
        i += 2;
        let depth = 1;
        while (i < n && depth > 0) {
          const ic = src[i];
          const inext = src[i + 1];
          if (ic === '/' && inext === '/') {
            scanLineComment();
            continue;
          }
          if (ic === '/' && inext === '*') {
            scanBlockComment();
            continue;
          }
          if (ic === '"' || ic === "'") {
            scanQuoted(ic);
            continue;
          }
          if (ic === '`') {
            scanTemplate();
            continue;
          }
          if (ic === '{') depth += 1;
          else if (ic === '}') {
            depth -= 1;
            if (depth === 0) {
              emit('}');
              i += 1;
              break;
            }
          }
          out.push(ic);
          i += 1;
        }
        continue;
      }
      emit(c);
      i += 1;
      if (c === '`') break;
    }
  };

  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];
    if (ch === '/' && next === '/') {
      scanLineComment();
    } else if (ch === '/' && next === '*') {
      scanBlockComment();
    } else if (ch === '"' || ch === "'") {
      scanQuoted(ch);
    } else if (ch === '`') {
      scanTemplate();
    } else if (ch === '/' && next !== '/' && next !== '*' && canStartRegexLiteral(src, i)) {
      emit('/');
      i += 1;
      let inClass = false;
      while (i < n && src[i] !== '\n') {
        const rc = src[i];
        if (rc === '\\') {
          emit(rc);
          if (i + 1 < n) emit(src[i + 1]);
          i += 2;
          continue;
        }
        if (rc === '[') inClass = true;
        else if (rc === ']') inClass = false;
        else if (rc === '/' && !inClass) {
          emit('/');
          i += 1;
          while (i < n && /[a-z]/i.test(src[i])) {
            emit(src[i]);
            i += 1;
          }
          break;
        }
        emit(rc);
        i += 1;
      }
    } else {
      out.push(ch);
      i += 1;
    }
  }

  return out.join('');
}

export function extractSvelteScriptBlocks(source) {
  const blocks = [];
  const re = /<script\b([^>]*)>([\s\S]*?)<\/script>/gi;
  for (const match of source.matchAll(re)) {
    const attrs = match[1] ?? '';
    const contentStart = match.index + match[0].indexOf('>') + 1;
    blocks.push({
      attrs,
      content: match[2],
      tagLine: lineNumberAt(source, match.index),
      baseLineOffset: lineNumberAt(source, contentStart) - 1,
      isModule: /\bmodule\b/.test(attrs) || /\bcontext\s*=\s*["']module["']/.test(attrs),
    });
  }
  return blocks;
}

export function extractSvelteStyleBlocks(source) {
  const blocks = [];
  const re = /<style\b[^>]*>([\s\S]*?)<\/style>/gi;
  for (const match of source.matchAll(re)) {
    const contentStart = match.index + match[0].indexOf('>') + 1;
    blocks.push({
      content: match[1],
      baseLineOffset: lineNumberAt(source, contentStart) - 1,
    });
  }
  return blocks;
}

export function extractSvelteTemplateExpressions(masked) {
  const exprs = [];
  const n = masked.length;
  let i = 0;
  while (i < n) {
    if (masked[i] === '{') {
      const start = i + 1;
      let depth = 1;
      let quote = null;
      i += 1;
      while (i < n && depth > 0) {
        const ch = masked[i];
        if (quote) {
          if (ch === '\\') {
            i += 2;
            continue;
          }
          if (ch === quote) quote = null;
          i += 1;
          continue;
        }
        if (ch === '"' || ch === "'" || ch === '`') {
          quote = ch;
          i += 1;
          continue;
        }
        if (ch === '{') depth += 1;
        else if (ch === '}') {
          depth -= 1;
          if (depth === 0) break;
        }
        i += 1;
      }
      exprs.push({
        content: masked.slice(start, i),
        baseLineOffset: lineNumberAt(masked, start) - 1,
      });
    }
    i += 1;
  }
  return exprs;
}

export function scanSvelteOpenTags(source) {
  const masked = stripHtmlComments(
    source
      .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, (m) => m.replace(/[^\n]/g, ' '))
      .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, (m) => m.replace(/[^\n]/g, ' ')),
  );

  const tags = [];
  const n = masked.length;
  let i = 0;

  while (i < n) {
    if (masked[i] === '<' && /[a-zA-Z]/.test(masked[i + 1] ?? '')) {
      const start = i;
      let j = i + 1;
      while (j < n && /[a-zA-Z0-9_.:-]/.test(masked[j])) j += 1;
      const tagName = masked.slice(i + 1, j);

      let braceDepth = 0;
      let quote = null;
      while (j < n) {
        const ch = masked[j];
        if (quote) {
          if (ch === '\\') {
            j += 2;
            continue;
          }
          if (quote === '`' && ch === '$' && masked[j + 1] === '{') {
            j += 2;
            let innerDepth = 1;
            let innerQuote = null;
            while (j < n && innerDepth > 0) {
              const ic = masked[j];
              if (innerQuote) {
                if (ic === '\\') {
                  j += 2;
                  continue;
                }
                if (ic === innerQuote) innerQuote = null;
                j += 1;
                continue;
              }
              if (ic === '"' || ic === "'" || ic === '`') {
                innerQuote = ic;
                j += 1;
                continue;
              }
              if (ic === '{') innerDepth += 1;
              else if (ic === '}') innerDepth -= 1;
              j += 1;
            }
            continue;
          }
          if (ch === quote) quote = null;
          j += 1;
          continue;
        }
        if (ch === '"' || ch === "'" || ch === '`') {
          quote = ch;
          j += 1;
          continue;
        }
        if (ch === '{') braceDepth += 1;
        else if (ch === '}' && braceDepth > 0) braceDepth -= 1;
        else if (ch === '>' && braceDepth === 0) {
          const raw = masked.slice(start, j + 1);
          const attrs = masked.slice(start + 1 + tagName.length, j);
          tags.push({
            tagName,
            raw,
            attrs,
            line: lineNumberAt(masked, start),
            start,
            end: j + 1,
            selfClosing: raw.endsWith('/>'),
          });
          j += 1;
          break;
        }
        j += 1;
      }
      i = j;
    } else {
      i += 1;
    }
  }

  return { tags, masked };
}

export function extractClassAttrText(attrs) {
  const chunks = [];
  const n = attrs.length;
  let i = 0;

  while (i < n) {
    const directiveMatch = attrs.slice(i).match(/^(?:^|\s)class:([a-zA-Z_-][a-zA-Z0-9_-]*)/);
    if (directiveMatch) {
      chunks.push(directiveMatch[1]);
      i += directiveMatch[0].length;
      continue;
    }

    const classMatch = attrs.slice(i).match(/^(?:^|\s)class\s*=\s*/);
    if (classMatch) {
      i += classMatch[0].length;
      const start = i;
      const ch = attrs[i];
      if (ch === '"' || ch === "'") {
        i += 1;
        while (i < n && attrs[i] !== ch) {
          if (attrs[i] === '\\') i += 2;
          else i += 1;
        }
        chunks.push(attrs.slice(start + 1, i));
        i += 1;
      } else if (ch === '{') {
        let depth = 0;
        let quote = null;
        while (i < n) {
          const c = attrs[i];
          if (quote) {
            if (c === '\\') {
              i += 2;
              continue;
            }
            if (c === quote) quote = null;
            i += 1;
            continue;
          }
          if (c === '"' || c === "'" || c === '`') {
            quote = c;
            i += 1;
            continue;
          }
          if (c === '{') depth += 1;
          else if (c === '}') {
            depth -= 1;
            if (depth === 0) {
              i += 1;
              break;
            }
          }
          i += 1;
        }
        chunks.push(attrs.slice(start, i));
      }
      continue;
    }
    i += 1;
  }

  return chunks.join(' ');
}

/**
 * 统一遍历 `.svelte`（`<script>` + 模板 `{...}` 表达式）或普通 JS/TS 文件的代码切片。
 */
export function scanSourceCodeChunks(source, ext, { includeTemplateExprs = true } = {}, onChunk) {
  if (ext === '.svelte') {
    for (const blk of extractSvelteScriptBlocks(stripHtmlComments(source))) {
      onChunk(blk.content, blk.baseLineOffset);
    }
    if (includeTemplateExprs) {
      const { masked } = scanSvelteOpenTags(source);
      for (const expr of extractSvelteTemplateExpressions(masked)) {
        onChunk(expr.content, expr.baseLineOffset);
      }
    }
  } else {
    onChunk(source, 0);
  }
}
