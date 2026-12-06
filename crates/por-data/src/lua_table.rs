use std::collections::BTreeMap;

/// Pure-Rust AST representation of Lua data tables used in `PathOfBuilding-PoE2/src/Data/`.
#[derive(Debug, Clone, PartialEq)]
pub enum LuaValue {
    Nil,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<LuaValue>),
    Table(BTreeMap<String, LuaValue>),
    /// Represents simple Lua helper calls inside data files, e.g. `mod("Life", "BASE", 10)` or `flag("...")`.
    Call {
        name: String,
        args: Vec<LuaValue>,
    },
}

impl LuaValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            LuaValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            LuaValue::Number(n) => Some(*n),
            LuaValue::String(s) => s.parse::<f64>().ok(),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            LuaValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_table(&self) -> Option<&BTreeMap<String, LuaValue>> {
        match self {
            LuaValue::Table(t) => Some(t),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[LuaValue]> {
        match self {
            LuaValue::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&LuaValue> {
        match self {
            LuaValue::Table(t) => t.get(key),
            _ => None,
        }
    }

    /// Collect all string entries whether stored as `Array` or numeric-keyed `Table`.
    pub fn string_list(&self) -> Vec<String> {
        match self {
            LuaValue::Array(arr) => arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
            LuaValue::Table(t) => t
                .values()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// Parse a PoB2 Lua data file into a map of top-level entries.
///
/// Handles both:
/// - `return { ... }` (e.g. `Gems.lua`, `ModRunes.lua`, `SkillStatMap.lua`)
/// - `tableName["Key"] = { ... }` statements (e.g. `Skills/*.lua`, `Bases/*.lua`)
pub fn parse_pob2_lua_file(src: &str) -> BTreeMap<String, LuaValue> {
    let mut parser = Parser::new(src);
    let mut entries = BTreeMap::new();

    loop {
        parser.skip_ws_and_comments();
        if parser.is_eof() {
            break;
        }

        // Skip `local ... = ...` declarations at the top of PoB2 files
        if parser.consume_keyword("local") {
            parser.skip_until_statement_end();
            continue;
        }

        // `return function(...) ... end` (used by PoB2 Skills/*.lua and Bases/*.lua)
        // or `return { ... }` (used by Gems.lua, ModRunes.lua, SkillStatMap.lua)
        if parser.consume_keyword("return") {
            parser.skip_ws_and_comments();
            if parser.consume_keyword("function") {
                parser.skip_ws_and_comments();
                if parser.consume_char('(') {
                    while let Some(c) = parser.advance() {
                        if c == ')' {
                            break;
                        }
                    }
                }
                continue;
            }
            if let Some(val) = parser.parse_value() {
                if let LuaValue::Table(map) = val {
                    for (k, v) in map {
                        entries.insert(k, v);
                    }
                } else {
                    entries.insert("__return__".to_string(), val);
                }
            }
            break;
        }

        // Stop at closing `end` of `return function(...) ... end`
        if parser.consume_keyword("end") {
            break;
        }

        // Assignment statement: `skills["LightningArrowPlayer"] = { ... }` or `itemBases["..."] = { ... }`
        if let Some(_ident) = parser.parse_ident() {
            parser.skip_ws_and_comments();
            if parser.peek_char() == Some('[') {
                parser.advance(); // '['
                parser.skip_ws_and_comments();
                let key = parser.parse_key_expr();
                parser.skip_ws_and_comments();
                let _ = parser.consume_char(']');
                parser.skip_ws_and_comments();
                if parser.consume_char('=') {
                    parser.skip_ws_and_comments();
                    if let (Some(k), Some(v)) = (key, parser.parse_value()) {
                        entries.insert(k, v);
                    }
                    let _ = parser.consume_char(';');
                    continue;
                }
            } else if parser.peek_char() == Some('.') {
                // `foo.bar = ...`
                parser.advance();
                let sub = parser.parse_ident();
                parser.skip_ws_and_comments();
                if parser.consume_char('=') {
                    parser.skip_ws_and_comments();
                    if let (Some(k), Some(v)) = (sub, parser.parse_value()) {
                        entries.insert(k, v);
                    }
                    let _ = parser.consume_char(';');
                    continue;
                }
            }
        }

        // Unrecognized token: advance safely to avoid infinite loops
        parser.advance();
    }

    entries
}

struct Parser<'a> {
    bytes: &'a [u8],
    src: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            src,
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek_char(&self) -> Option<char> {
        self.src[self.pos..].chars().next()
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek_char()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn starts_with(&self, s: &str) -> bool {
        self.src[self.pos..].starts_with(s)
    }

    fn consume_char(&mut self, expected: char) -> bool {
        if self.peek_char() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn consume_keyword(&mut self, kw: &str) -> bool {
        if !self.starts_with(kw) {
            return false;
        }
        let after = self.pos + kw.len();
        if let Some(next_ch) = self.src[after..].chars().next() {
            if next_ch.is_ascii_alphanumeric() || next_ch == '_' {
                return false;
            }
        }
        self.pos = after;
        true
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(c) = self.peek_char() {
                if c.is_whitespace() {
                    self.advance();
                } else {
                    break;
                }
            }
            if self.starts_with("--[[") {
                self.pos += 4;
                if let Some(end) = self.src[self.pos..].find("]]") {
                    self.pos += end + 2;
                } else {
                    self.pos = self.bytes.len();
                }
            } else if self.starts_with("--") {
                while let Some(c) = self.advance() {
                    if c == '\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn skip_until_statement_end(&mut self) {
        let mut depth = 0usize;
        while !self.is_eof() {
            self.skip_ws_and_comments();
            if self.is_eof() {
                break;
            }
            match self.peek_char() {
                Some('{') | Some('(') => {
                    depth += 1;
                    self.advance();
                }
                Some('}') | Some(')') => {
                    depth = depth.saturating_sub(1);
                    self.advance();
                }
                Some('"') | Some('\'') => {
                    let _ = self.parse_string();
                }
                Some('\n') if depth == 0 => {
                    self.advance();
                    break;
                }
                Some(';') if depth == 0 => {
                    self.advance();
                    break;
                }
                _ => {
                    // Stop if we hit a newline in raw text at depth 0
                    let start = self.pos;
                    self.advance();
                    if depth == 0 && self.src[start..self.pos].contains('\n') {
                        break;
                    }
                    // Also check if next line begins a new top-level statement
                    if depth == 0 {
                        let rest = &self.src[self.pos..];
                        if let Some(nl) = rest.find('\n') {
                            // Only break if there's no open brace on this line
                            let line_rest = &rest[..nl];
                            if !line_rest.contains('{') && !line_rest.contains('(') {
                                self.pos += nl + 1;
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    fn parse_ident(&mut self) -> Option<String> {
        self.skip_ws_and_comments();
        let start = self.pos;
        let first = self.peek_char()?;
        if !(first.is_ascii_alphabetic() || first == '_') {
            return None;
        }
        self.advance();
        while let Some(c) = self.peek_char() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.advance();
            } else {
                break;
            }
        }
        Some(self.src[start..self.pos].to_string())
    }

    fn parse_key_expr(&mut self) -> Option<String> {
        self.skip_ws_and_comments();
        match self.peek_char()? {
            '"' | '\'' => self.parse_string(),
            c if c.is_ascii_digit() || c == '-' => self.parse_number().map(|n| {
                if (n - n.trunc()).abs() < 1e-9 {
                    format!("{}", n as i64)
                } else {
                    format!("{n}")
                }
            }),
            _ => {
                // Dotted identifier like `[SkillType.Attack]`
                let mut name = self.parse_ident()?;
                while self.consume_char('.') {
                    if let Some(part) = self.parse_ident() {
                        name.push('.');
                        name.push_str(&part);
                    }
                }
                Some(name)
            }
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        self.skip_ws_and_comments();
        if self.starts_with("[[") {
            self.pos += 2;
            if let Some(end) = self.src[self.pos..].find("]]") {
                let s = self.src[self.pos..self.pos + end].to_string();
                self.pos += end + 2;
                return Some(s);
            }
            return None;
        }
        let quote = self.peek_char()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        self.advance();
        let mut out = String::new();
        while let Some(c) = self.advance() {
            if c == quote {
                return Some(out);
            } else if c == '\\' {
                if let Some(esc) = self.advance() {
                    match esc {
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        '\\' => out.push('\\'),
                        '"' => out.push('"'),
                        '\'' => out.push('\''),
                        other => out.push(other),
                    }
                }
            } else {
                out.push(c);
            }
        }
        Some(out)
    }

    fn parse_number(&mut self) -> Option<f64> {
        self.skip_ws_and_comments();
        let start = self.pos;
        if self.peek_char() == Some('-') || self.peek_char() == Some('+') {
            self.advance();
        }
        if self.starts_with("0x") || self.starts_with("0X") {
            self.pos += 2;
            let hex_start = self.pos;
            while let Some(c) = self.peek_char() {
                if c.is_ascii_hexdigit() {
                    self.advance();
                } else {
                    break;
                }
            }
            return i64::from_str_radix(&self.src[hex_start..self.pos], 16)
                .ok()
                .map(|v| v as f64);
        }
        let mut has_digit = false;
        while let Some(c) = self.peek_char() {
            if c.is_ascii_digit() {
                has_digit = true;
                self.advance();
            } else {
                break;
            }
        }
        if self.peek_char() == Some('.') {
            self.advance();
            while let Some(c) = self.peek_char() {
                if c.is_ascii_digit() {
                    has_digit = true;
                    self.advance();
                } else {
                    break;
                }
            }
        }
        if matches!(self.peek_char(), Some('e') | Some('E')) {
            self.advance();
            if matches!(self.peek_char(), Some('+') | Some('-')) {
                self.advance();
            }
            while let Some(c) = self.peek_char() {
                if c.is_ascii_digit() {
                    self.advance();
                } else {
                    break;
                }
            }
        }
        if !has_digit {
            self.pos = start;
            return None;
        }
        self.src[start..self.pos].parse::<f64>().ok()
    }

    fn parse_value(&mut self) -> Option<LuaValue> {
        self.skip_ws_and_comments();
        let ch = self.peek_char()?;

        let mut val = match ch {
            '{' => self.parse_table()?,
            '"' | '\'' => LuaValue::String(self.parse_string()?),
            '[' if self.starts_with("[[") => LuaValue::String(self.parse_string()?),
            c if c.is_ascii_digit() || c == '-' || c == '+' => {
                LuaValue::Number(self.parse_number()?)
            }
            _ => {
                if self.consume_keyword("true") {
                    LuaValue::Bool(true)
                } else if self.consume_keyword("false") {
                    LuaValue::Bool(false)
                } else if self.consume_keyword("nil") {
                    LuaValue::Nil
                } else {
                    let mut name = self.parse_ident()?;
                    // Handle dotted references like `SkillType.Attack`, `ModFlag.Hit`, `bit.bor(...)`
                    while self.consume_char('.') {
                        if let Some(part) = self.parse_ident() {
                            name.push('.');
                            name.push_str(&part);
                        }
                    }
                    self.skip_ws_and_comments();
                    if self.consume_char('(') {
                        let mut args = Vec::new();
                        loop {
                            self.skip_ws_and_comments();
                            if self.consume_char(')') || self.is_eof() {
                                break;
                            }
                            if let Some(arg) = self.parse_value() {
                                args.push(arg);
                            } else {
                                self.advance();
                            }
                            self.skip_ws_and_comments();
                            let _ = self.consume_char(',');
                        }
                        LuaValue::Call { name, args }
                    } else {
                        LuaValue::String(name)
                    }
                }
            }
        };

        // Handle simple binary operators used in PoB2 data files (e.g. `1 / 2`, `"a" .. "b"`, `1 + 2`)
        loop {
            self.skip_ws_and_comments();
            if self.starts_with("..") {
                self.pos += 2;
                if let Some(rhs) = self.parse_value() {
                    if let (LuaValue::String(mut a), LuaValue::String(b)) = (val.clone(), rhs) {
                        a.push_str(&b);
                        val = LuaValue::String(a);
                    }
                    continue;
                }
            } else if matches!(self.peek_char(), Some('+') | Some('-') | Some('*') | Some('/')) {
                // Only treat `-` as binary op if not a comment `--`
                if self.starts_with("--") {
                    break;
                }
                let op = self.advance().unwrap();
                if let Some(rhs) = self.parse_value() {
                    if let (LuaValue::Number(a), LuaValue::Number(b)) = (&val, &rhs) {
                        val = LuaValue::Number(match op {
                            '+' => a + b,
                            '-' => a - b,
                            '*' => a * b,
                            '/' => if *b != 0.0 { a / b } else { 0.0 },
                            _ => *a,
                        });
                    }
                    continue;
                }
            }
            break;
        }

        Some(val)
    }

    fn parse_table(&mut self) -> Option<LuaValue> {
        if !self.consume_char('{') {
            return None;
        }
        let mut map = BTreeMap::new();
        let mut array = Vec::new();
        let mut has_named_keys = false;
        let mut next_idx: usize = 1;

        loop {
            self.skip_ws_and_comments();
            if self.consume_char('}') || self.is_eof() {
                break;
            }

            if self.peek_char() == Some('[') {
                // `[key] = value`
                has_named_keys = true;
                self.advance();
                let key = self.parse_key_expr();
                self.skip_ws_and_comments();
                let _ = self.consume_char(']');
                self.skip_ws_and_comments();
                if self.consume_char('=') {
                    if let (Some(k), Some(v)) = (key, self.parse_value()) {
                        map.insert(k, v);
                    }
                }
            } else {
                // Lookahead for `ident = value` vs positional element
                let saved = self.pos;
                let maybe_ident = self.parse_ident();
                self.skip_ws_and_comments();
                if let Some(ident) = maybe_ident.filter(|_| {
                    self.peek_char() == Some('=') && !self.starts_with("==")
                }) {
                    has_named_keys = true;
                    self.advance(); // '='
                    if let Some(v) = self.parse_value() {
                        map.insert(ident, v);
                    }
                } else {
                    self.pos = saved;
                    if let Some(v) = self.parse_value() {
                        array.push(v.clone());
                        map.insert(next_idx.to_string(), v);
                        next_idx += 1;
                    } else {
                        self.advance();
                    }
                }
            }

            self.skip_ws_and_comments();
            let _ = self.consume_char(',') || self.consume_char(';');
        }

        if has_named_keys {
            Some(LuaValue::Table(map))
        } else {
            Some(LuaValue::Array(array))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pob2_skill_assignment_table() {
        let lua = r#"
-- Path of Building 2 sample
local skills, mod, flag, skill = ...
skills["LightningArrowPlayer"] = {
    name = "Lightning Arrow",
    castTime = 1,
    skillTypes = { [SkillType.Attack] = true, [SkillType.Projectile] = true },
    statSets = {
        [1] = {
            baseEffectiveness = 1.55,
            levels = {
                [20] = { damageEffectiveness = 1.68, critChance = 5 },
            },
        },
    },
}
"#;
        let parsed = parse_pob2_lua_file(lua);
        let la = parsed.get("LightningArrowPlayer").expect("skill should exist");
        assert_eq!(la.get("name").and_then(LuaValue::as_str), Some("Lightning Arrow"));
        assert_eq!(la.get("castTime").and_then(LuaValue::as_f64), Some(1.0));
        let st = la.get("skillTypes").and_then(LuaValue::as_table).unwrap();
        assert_eq!(st.get("SkillType.Attack").and_then(LuaValue::as_bool), Some(true));
    }

    #[test]
    fn parses_return_table() {
        let lua = r#"
return {
    ["Metadata/Items/Gems/SkillGemSpark"] = {
        name = "Spark",
        grantedEffectId = "SparkPlayer",
        tags = { spell = true, lightning = true },
    },
}
"#;
        let parsed = parse_pob2_lua_file(lua);
        let spark = parsed.get("Metadata/Items/Gems/SkillGemSpark").unwrap();
        assert_eq!(spark.get("name").and_then(LuaValue::as_str), Some("Spark"));
        assert_eq!(
            spark.get("grantedEffectId").and_then(LuaValue::as_str),
            Some("SparkPlayer")
        );
    }
}
