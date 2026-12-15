package main

import (
	"bufio"
	"errors"
	"fmt"
	"os"
	"strconv"
	"strings"
	"unicode/utf8"
)

type parser struct {
	text string
	pos  int
}

func (p *parser) peek() (byte, bool) {
	for p.pos < len(p.text) {
		ch := p.text[p.pos]
		if ch != ' ' && ch != '\t' {
			return ch, true
		}
		p.pos++
	}
	return 0, false
}

func (p *parser) operand() (float64, error) {
	ch, ok := p.peek()
	if !ok {
		return 0, errors.New("数値または式が必要です")
	}
	switch ch {
	case '+', '-':
		p.pos++
		value, err := p.operand()
		if ch == '-' {
			value = -value
		}
		return value, err
	case '(':
		p.pos++
		value, err := p.expression(1)
		if err != nil {
			return 0, err
		}
		if close, _ := p.peek(); close != ')' {
			return 0, errors.New("閉じ括弧が必要です")
		}
		p.pos++
		return value, nil
	}

	start := p.pos
	for p.pos < len(p.text) {
		ch := p.text[p.pos]
		if ch != '.' && (ch < '0' || ch > '9') {
			break
		}
		p.pos++
	}
	value, err := strconv.ParseFloat(p.text[start:p.pos], 64)
	if err != nil {
		return 0, errors.New("数値が必要です")
	}
	return value, nil
}

func priorityOf(op byte) int {
	switch op {
	case '+', '-':
		return 1
	case '*', '/':
		return 2
	}
	return 0
}

func (p *parser) expression(minimum int) (float64, error) {
	left, err := p.operand()
	if err != nil {
		return 0, err
	}
	for {
		op, _ := p.peek()
		priority := priorityOf(op)
		if priority < minimum {
			return left, nil
		}
		p.pos++
		right, err := p.expression(priority + 1)
		if err != nil {
			return 0, err
		}
		switch op {
		case '+':
			left += right
		case '-':
			left -= right
		case '*':
			left *= right
		case '/':
			if right == 0 {
				return 0, errors.New("ゼロで割れません")
			}
			left /= right
		}
	}
}

func calculate(text string) (float64, error) {
	if utf8.RuneCountInString(text) > 100 {
		return 0, errors.New("式は100文字以内で入力してください")
	}
	p := parser{text: text}
	value, err := p.expression(1)
	if err != nil {
		return 0, err
	}
	if _, extra := p.peek(); extra {
		return 0, errors.New("式の末尾に余分な文字があります")
	}
	return value, nil
}

func main() {
	scanner := bufio.NewScanner(os.Stdin)
	for scanner.Scan() {
		text := strings.TrimSpace(scanner.Text())
		if text == "quit" {
			break
		}
		if text == "" {
			continue
		}
		value, err := calculate(text)
		if err != nil {
			fmt.Fprintln(os.Stderr, "エラー:", err)
			continue
		}
		fmt.Println(value)
	}
	if err := scanner.Err(); err != nil {
		fmt.Fprintln(os.Stderr, "入力エラー:", err)
		os.Exit(1)
	}
}
