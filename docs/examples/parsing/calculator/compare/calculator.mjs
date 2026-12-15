import { createInterface } from 'node:readline';

const priorityOf = new Map([['+', 1], ['-', 1], ['*', 2], ['/', 2]]);

function calculate(text) {
  if ([...text].length > 100) throw new Error('式は100文字以内で入力してください');
  let pos = 0;
  const number = /[0-9.]+/y;

  function peek() {
    while (text[pos] === ' ' || text[pos] === '\t') pos++;
    return text[pos];
  }

  function operand() {
    const ch = peek();
    if (ch === undefined) throw new Error('数値または式が必要です');
    if (ch === '+' || ch === '-') {
      pos++;
      const value = operand();
      return ch === '-' ? -value : value;
    }
    if (ch === '(') {
      pos++;
      const value = expression(1);
      if (peek() !== ')') throw new Error('閉じ括弧が必要です');
      pos++;
      return value;
    }

    number.lastIndex = pos;
    const token = number.exec(text);
    if (!token) throw new Error('数値が必要です');
    const value = Number(token[0]);
    if (!Number.isFinite(value)) throw new Error('数値が必要です');
    pos = number.lastIndex;
    return value;
  }

  function expression(minimum) {
    let left = operand();
    while (true) {
      const op = peek();
      const priority = priorityOf.get(op) ?? 0;
      if (priority < minimum) return left;
      pos++;
      const right = expression(priority + 1);
      switch (op) {
        case '+': left += right; break;
        case '-': left -= right; break;
        case '*': left *= right; break;
        case '/':
          if (right === 0) throw new Error('ゼロで割れません');
          left /= right;
          break;
      }
    }
  }

  const value = expression(1);
  if (peek() !== undefined) throw new Error('式の末尾に余分な文字があります');
  return value;
}

const lines = createInterface({ input: process.stdin, crlfDelay: Infinity });
try {
  for await (const line of lines) {
    const text = line.trim();
    if (text === 'quit') break;
    if (text === '') continue;
    try {
      console.log(calculate(text));
    } catch (error) {
      console.error(`エラー: ${error.message}`);
    }
  }
} finally {
  lines.close();
  process.stdin.pause();
}
