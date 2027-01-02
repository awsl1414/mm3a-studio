/**
 * 共享 Rust 源码行号保持词法剥离与语法块定位工具。
 *
 * 供 verify_rust_architecture 与其他静态审计脚本复用，避免多份重复实现
 * 嵌套块注释 / 原始字符串 / 字符字面量 / `#[cfg(test)]` 剥离器。
 */

/**
 * 行号保持的 Rust 词法清理器：剥离行注释与嵌套块注释；
 * 当 `stripLiterals` 为 true 时同步抹除原始字符串、普通字符串与字符字面量（保留生命周期 `'a`）。
 */
export function stripRustCommentsAndLiterals(src, { stripLiterals = true } = {}) {
  const out = [];
  const n = src.length;
  let i = 0;

  const pushBlank = (ch) => {
    out.push(ch === '\n' ? '\n' : ' ');
  };

  while (i < n) {
    const ch = src[i];
    const next = src[i + 1];

    // 行注释
    if (ch === '/' && next === '/') {
      while (i < n && src[i] !== '\n') {
        out.push(' ');
        i += 1;
      }
      continue;
    }

    // 嵌套块注释
    if (ch === '/' && next === '*') {
      let depth = 1;
      out.push(' ', ' ');
      i += 2;
      while (i < n && depth > 0) {
        if (src[i] === '/' && src[i + 1] === '*') {
          depth += 1;
          out.push(' ', ' ');
          i += 2;
        } else if (src[i] === '*' && src[i + 1] === '/') {
          depth -= 1;
          out.push(' ', ' ');
          i += 2;
        } else {
          pushBlank(src[i]);
          i += 1;
        }
      }
      continue;
    }

    // 原始字符串 r#"..."# / br#"..."# / cr#"..."#（须避免紧跟标识符尾部如 foo_r#"）
    const prevIsIdent = i > 0 && /[A-Za-z0-9_]/.test(src[i - 1]);
    if (
      !prevIsIdent &&
      (ch === 'r' || ch === 'b' || ch === 'c') &&
      (next === '"' || next === '#' || next === 'r')
    ) {
      const rawMatch = src.slice(i).match(/^(?:[bc]?r)(#*)"/);
      if (rawMatch) {
        const prefixLen = rawMatch[0].length;
        const closing = `"${rawMatch[1]}`;
        for (let k = 0; k < prefixLen; k += 1) {
          if (stripLiterals) pushBlank(src[i + k]);
          else out.push(src[i + k]);
        }
        i += prefixLen;
        while (i < n) {
          if (src.startsWith(closing, i)) {
            for (let k = 0; k < closing.length; k += 1) {
              if (stripLiterals) pushBlank(src[i + k]);
              else out.push(src[i + k]);
            }
            i += closing.length;
            break;
          }
          if (stripLiterals) pushBlank(src[i]);
          else out.push(src[i]);
          i += 1;
        }
        continue;
      }

      // 非原始字节串 b"..." 与 C 字符串 c"..."（支持反斜杠转义 \" 与 \\）
      if ((ch === 'b' || ch === 'c') && next === '"') {
        if (stripLiterals) out.push(' ', ' ');
        else out.push(ch, next);
        i += 2;
        while (i < n) {
          const c = src[i];
          if (c === '\\' && i + 1 < n) {
            if (stripLiterals) {
              pushBlank(c);
              pushBlank(src[i + 1]);
            } else {
              out.push(c, src[i + 1]);
            }
            i += 2;
            continue;
          }
          if (stripLiterals) pushBlank(c);
          else out.push(c);
          i += 1;
          if (c === '"') break;
        }
        continue;
      }
    }

    // 普通字符串
    if (ch === '"') {
      if (stripLiterals) out.push(' ');
      else out.push(ch);
      i += 1;
      while (i < n) {
        const c = src[i];
        if (c === '\\' && i + 1 < n) {
          if (stripLiterals) {
            pushBlank(c);
            pushBlank(src[i + 1]);
          } else {
            out.push(c, src[i + 1]);
          }
          i += 2;
          continue;
        }
        if (stripLiterals) pushBlank(c);
        else out.push(c);
        i += 1;
        if (c === '"') break;
      }
      continue;
    }

    // 字符字面量（如 '{', '}', '"', '\'', '\\', '\x7f', '\u{1F600}'），跳过生命周期 'a / 'static
    if (ch === "'") {
      if (next === '\\' && i + 2 < n) {
        const endQuote = src.indexOf("'", i + 3);
        if (endQuote !== -1 && endQuote - i <= 12 && !src.slice(i, endQuote).includes('\n')) {
          for (let k = i; k <= endQuote; k += 1) {
            if (stripLiterals) pushBlank(src[k]);
            else out.push(src[k]);
          }
          i = endQuote + 1;
          continue;
        }
      } else if (next && next !== '\n' && next !== "'" && src[i + 2] === "'") {
        if (stripLiterals) out.push(' ', ' ', ' ');
        else out.push(ch, next, "'");
        i += 3;
        continue;
      }
    }

    out.push(ch);
    i += 1;
  }

  return out.join('');
}

export function findBalancedBrace(codeOnly, openBraceIdx) {
  let depth = 0;
  for (let i = openBraceIdx; i < codeOnly.length; i += 1) {
    const ch = codeOnly[i];
    if (ch === '{') depth += 1;
    else if (ch === '}') {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

export function skipRustAttributes(code, startIdx) {
  let idx = startIdx;
  const n = code.length;
  while (idx < n) {
    while (idx < n && /\s/.test(code[idx])) idx += 1;
    if (code[idx] === '#' && code[idx + 1] === '[') {
      let depth = 0;
      while (idx < n) {
        if (code[idx] === '[') depth += 1;
        else if (code[idx] === ']') {
          depth -= 1;
          if (depth === 0) {
            idx += 1;
            break;
          }
        }
        idx += 1;
      }
    } else {
      break;
    }
  }
  return idx;
}

/**
 * 行号保持地抹除 `#[cfg(test)]` 修饰的模块、函数与声明（输入已剥离注释与字面量）。
 */
export function stripRustTestItems(codeOnly) {
  const chars = [...codeOnly];
  const re = /#\[cfg\(\s*test\s*\)\]/g;
  const n = codeOnly.length;

  for (const match of codeOnly.matchAll(re)) {
    let idx = skipRustAttributes(codeOnly, match.index + match[0].length);
    while (idx < n && codeOnly[idx] !== '{' && codeOnly[idx] !== ';') {
      idx += 1;
    }
    if (idx >= n) break;

    if (codeOnly[idx] === ';') {
      for (let k = match.index; k <= idx; k += 1) {
        if (chars[k] !== '\n') chars[k] = ' ';
      }
      continue;
    }

    const endBrace = findBalancedBrace(codeOnly, idx);
    const end = endBrace === -1 ? n : endBrace + 1;
    for (let k = match.index; k < end; k += 1) {
      if (chars[k] !== '\n') chars[k] = ' ';
    }
  }

  return chars.join('');
}
