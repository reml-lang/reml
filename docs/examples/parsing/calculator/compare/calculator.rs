use std::io::{self, BufRead};

struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl Parser<'_> {
    fn peek(&mut self) -> Option<u8> {
        let bytes = self.text.as_bytes();
        while matches!(bytes.get(self.pos), Some(b' ' | b'\t')) {
            self.pos += 1;
        }
        bytes.get(self.pos).copied()
    }

    fn operand(&mut self) -> Result<f64, &'static str> {
        match self.peek() {
            None => Err("数値または式が必要です"),
            Some(sign @ (b'+' | b'-')) => {
                self.pos += 1;
                let value = self.operand()?;
                Ok(if sign == b'-' { -value } else { value })
            }
            Some(b'(') => {
                self.pos += 1;
                let value = self.expression(1)?;
                if self.peek() != Some(b')') {
                    return Err("閉じ括弧が必要です");
                }
                self.pos += 1;
                Ok(value)
            }
            Some(_) => {
                let start = self.pos;
                let bytes = self.text.as_bytes();
                while matches!(bytes.get(self.pos), Some(b'0'..=b'9' | b'.')) {
                    self.pos += 1;
                }
                match self.text[start..self.pos].parse::<f64>() {
                    Ok(value) if value.is_finite() => Ok(value),
                    _ => Err("数値が必要です"),
                }
            }
        }
    }

    fn expression(&mut self, minimum: u8) -> Result<f64, &'static str> {
        let mut left = self.operand()?;
        loop {
            let op = self.peek();
            let priority = match op {
                Some(b'+' | b'-') => 1,
                Some(b'*' | b'/') => 2,
                _ => break,
            };
            if priority < minimum {
                break;
            }
            self.pos += 1;
            let right = self.expression(priority + 1)?;
            left = match op {
                Some(b'+') => left + right,
                Some(b'-') => left - right,
                Some(b'*') => left * right,
                _ if right == 0.0 => return Err("ゼロで割れません"),
                _ => left / right,
            };
        }
        Ok(left)
    }
}

fn calculate(text: &str) -> Result<f64, &'static str> {
    if text.chars().count() > 100 {
        return Err("式は100文字以内で入力してください");
    }
    let mut parser = Parser { text, pos: 0 };
    let value = parser.expression(1)?;
    if parser.peek().is_some() {
        return Err("式の末尾に余分な文字があります");
    }
    Ok(value)
}

fn main() -> io::Result<()> {
    for line in io::stdin().lock().lines() {
        let line = line?;
        let text = line.trim();
        if text == "quit" {
            break;
        }
        if text.is_empty() {
            continue;
        }
        match calculate(text) {
            Ok(value) => println!("{value}"),
            Err(message) => eprintln!("エラー: {message}"),
        }
    }
    Ok(())
}
