use crate::error::ServerError;

/// Zero-Copy Command AST ที่ยืม `&'a str` ตรงจาก line buffer ของ TCP connection (บท 01, 07)
/// ไม่มีการ allocate `String` ระหว่าง parse เลย!
#[derive(Debug, PartialEq, Eq)]
pub enum Command<'a> {
    Ping,
    Get {
        key: &'a str,
    },
    Set {
        key: &'a str,
        value: &'a str,
        ttl_secs: Option<u64>,
    },
    Del {
        key: &'a str,
    },
    Keys,
    Stats,
    Quit,
}

/// Parse บรรทัดคำสั่งแบบ Zero-Copy
///
/// รูปแบบที่รองรับ:
/// - `PING`
/// - `GET <key>`
/// - `SET <key> <value> [EX <seconds>]`
/// - `DEL <key>`
/// - `KEYS`
/// - `STATS`
/// - `QUIT`
pub fn parse_command(line: &str) -> Result<Command<'_>, ServerError> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err(ServerError::Protocol("empty command".into()));
    }

    let mut parts = trimmed.split_whitespace();
    let op = parts.next().unwrap();

    if op.eq_ignore_ascii_case("PING") {
        return Ok(Command::Ping);
    }
    if op.eq_ignore_ascii_case("KEYS") {
        return Ok(Command::Keys);
    }
    if op.eq_ignore_ascii_case("STATS") {
        return Ok(Command::Stats);
    }
    if op.eq_ignore_ascii_case("QUIT") {
        return Ok(Command::Quit);
    }

    if op.eq_ignore_ascii_case("GET") {
        let key = parts
            .next()
            .ok_or_else(|| ServerError::Protocol("usage: GET <key>".into()))?;
        return Ok(Command::Get { key });
    }

    if op.eq_ignore_ascii_case("DEL") {
        let key = parts
            .next()
            .ok_or_else(|| ServerError::Protocol("usage: DEL <key>".into()))?;
        return Ok(Command::Del { key });
    }

    if op.eq_ignore_ascii_case("SET") {
        let key = parts
            .next()
            .ok_or_else(|| ServerError::Protocol("usage: SET <key> <value> [EX <sec>]".into()))?;
        let value = parts
            .next()
            .ok_or_else(|| ServerError::Protocol("usage: SET <key> <value> [EX <sec>]".into()))?;

        let ttl_secs = match parts.next() {
            None => None,
            Some(flag) if flag.eq_ignore_ascii_case("EX") => {
                let raw = parts
                    .next()
                    .ok_or_else(|| ServerError::Protocol("expected seconds after EX".into()))?;
                let secs = raw
                    .parse::<u64>()
                    .map_err(|_| ServerError::Protocol(format!("invalid TTL seconds: '{raw}'")))?;
                Some(secs)
            }
            Some(other) => {
                return Err(ServerError::Protocol(format!(
                    "unexpected token '{other}' (expected EX)"
                )));
            }
        };

        return Ok(Command::Set {
            key,
            value,
            ttl_secs,
        });
    }

    Err(ServerError::Protocol(format!("unknown command '{op}'")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_commands_zero_copy() {
        assert_eq!(parse_command("ping\r\n").unwrap(), Command::Ping);
        assert_eq!(
            parse_command("SET user:1 alice EX 30").unwrap(),
            Command::Set {
                key: "user:1",
                value: "alice",
                ttl_secs: Some(30),
            }
        );
        assert_eq!(
            parse_command("GET user:1").unwrap(),
            Command::Get { key: "user:1" }
        );
        assert!(parse_command("SET only_key").is_err());
        assert!(parse_command("SET k v EX notnum").is_err());
    }
}
