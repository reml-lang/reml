import math
import re
import sys


NUMBER = re.compile(r"[0-9.]+")
PRIORITY = {"+": 1, "-": 1, "*": 2, "/": 2}


class Parser:
    def __init__(self, text):
        self.text = text
        self.pos = 0

    def peek(self):
        while self.pos < len(self.text) and self.text[self.pos] in " \t":
            self.pos += 1
        return self.text[self.pos : self.pos + 1]

    def operand(self):
        ch = self.peek()
        if not ch:
            raise ValueError("数値または式が必要です")
        if ch in ("+", "-"):
            self.pos += 1
            value = self.operand()
            return -value if ch == "-" else value
        if ch == "(":
            self.pos += 1
            value = self.expression(1)
            if self.peek() != ")":
                raise ValueError("閉じ括弧が必要です")
            self.pos += 1
            return value

        token = NUMBER.match(self.text, self.pos)
        if token is None:
            raise ValueError("数値が必要です")
        try:
            value = float(token.group())
        except ValueError:
            raise ValueError("数値が必要です") from None
        if not math.isfinite(value):
            raise ValueError("数値が必要です")
        self.pos = token.end()
        return value

    def expression(self, minimum):
        left = self.operand()
        while True:
            op = self.peek()
            priority = PRIORITY.get(op, 0)
            if priority < minimum:
                return left
            self.pos += 1
            right = self.expression(priority + 1)
            if op == "+":
                left += right
            elif op == "-":
                left -= right
            elif op == "*":
                left *= right
            else:
                if right == 0:
                    raise ValueError("ゼロで割れません")
                left /= right


def calculate(text):
    if len(text) > 100:
        raise ValueError("式は100文字以内で入力してください")
    parser = Parser(text)
    value = parser.expression(1)
    if parser.peek():
        raise ValueError("式の末尾に余分な文字があります")
    return value


def main():
    for line in sys.stdin:
        text = line.strip()
        if text == "quit":
            break
        if not text:
            continue
        try:
            print(calculate(text), flush=True)
        except ValueError as error:
            print(f"エラー: {error}", file=sys.stderr)


if __name__ == "__main__":
    main()
