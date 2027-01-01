//! The address of a folder on a server, as a user types it.

use std::net::Ipv6Addr;

use oryn_words::later;

use crate::location::{Location, Protocol, Server, is_unseen};

/// Why an address leads nowhere.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Wrong {
    /// To show in the language of the user.
    pub words: &'static str,
    /// Whether it may have a password in it, which must not stay anywhere.
    pub secret: bool,
}

const PASSWORD: &str = later!(
    "Leave the password out of the address. Oryn asks for it when the server \
    wants one. An @ in the name of a folder is written as %40."
);
const NO_HOST: &str = later!(
    "The name of the server is missing or has odd characters. One with other \
    letters than a to z is written in its xn-- form."
);
const NO_PORT: &str = later!(
    "The port of the server is a number from 1 to 65535. A password does not \
    belong in the address."
);
const NO_USER: &str = later!("Type the name of the user too, as in sftp://name@server.");
const ABOVE: &str = later!(
    "Oryn does not know yet which folder is above ~. Type its whole path, as in \
    sftp://server/srv."
);
const ODD: &str = later!("The address has characters that no name can have.");

/// Who logs in to an FTP server without a name of one's own.
const NOBODY: &str = "anonymous";

/// Reads an address such as `sftp://me@host:2222/srv`, or returns None when `text`
/// is a path on this computer. `user` logs in when the address names nobody, except
/// on an FTP server. Without a folder it is the one that the user starts in, with an
/// empty path, and `~/` is what is below that one. What would be an address with a
/// password if it were written well is an error too.
pub(crate) fn read(text: &str, user: &str) -> Option<Result<Location, Wrong>> {
    let text = text.trim();
    // As `find` of the host does with a path.
    let inside = |quote| text.strip_prefix(quote)?.strip_suffix(quote);
    let text = inside('"').or_else(|| inside('\'')).unwrap_or(text).trim();
    let (scheme, rest) = text.split_once(':')?;
    let known = [Protocol::Sftp, Protocol::Ftps, Protocol::Ftp];
    let same = |protocol: &Protocol| protocol.scheme().eq_ignore_ascii_case(scheme);
    let known = known.into_iter().find(same);
    if let (Some(protocol), Some(rest)) = (known, rest.strip_prefix("//")) {
        return Some(read_rest(protocol, rest, user).map_err(|words| Wrong {
            words,
            secret: may_hold_password(rest),
        }));
    }
    // Before the `:` in a path is a slash, or the letter of a disk.
    if scheme.chars().count() < 2 {
        return None;
    }
    let secret = if scheme.contains(['/', '\\']) {
        lacks_colon(text, scheme)
    } else if known.is_some() || rest.starts_with('/') {
        let rest = rest.trim_start_matches('/');
        let server = rest.split('/').next().unwrap_or_default();
        has_password(rest) || (server.contains(':') && port_of(server) == Err(NO_PORT))
    } else {
        // As in `me:password@host`.
        rest.contains('@')
    };
    secret.then_some(Err(Wrong {
        words: PASSWORD,
        secret,
    }))
}

/// Whether it is `sftp//me:password@host`, or that without `sftp`. `start` is what is
/// before the first `:`. A share is `//server/share`, and no name of a server has a
/// `:`, so paths of this computer are something else.
fn lacks_colon(text: &str, start: &str) -> bool {
    let slashes = ['/', '\\'];
    let scheme = start.split(slashes).next().unwrap_or_default();
    let rest = &text[scheme.len()..];
    let begins = scheme.is_empty() || scheme.starts_with(|c: char| c.is_ascii_alphabetic());
    let user = start[scheme.len()..].trim_start_matches(slashes);
    begins
        && (rest.starts_with("//") || rest.starts_with("\\\\"))
        && !user.contains(slashes)
        && has_password(rest.trim_start_matches(slashes))
}

fn read_rest(protocol: Protocol, rest: &str, user: &str) -> Result<Location, &'static str> {
    if has_password(rest) {
        return Err(PASSWORD);
    }
    let (server, path) = match rest.find('/') {
        Some(slash) => rest.split_at(slash),
        None => (rest, ""),
    };
    let (typed, server) = server.rsplit_once('@').unwrap_or(("", server));
    let typed = decoded(typed)?;
    // It stands in the questions about the server.
    if typed.chars().any(is_unseen) {
        return Err(ODD);
    }
    let user = match &*typed {
        "" if protocol == Protocol::Ftp => NOBODY,
        "" => user,
        typed => typed,
    };
    let (host, _) = host_and_port(server)?;
    let port = port_of(server)?;
    if user.is_empty() {
        return Err(NO_USER);
    }
    let server = Server {
        protocol,
        user: user.into(),
        host,
        port: port.unwrap_or(protocol.port()),
    };
    // A folder with that name is `%7E`.
    let path = match path.strip_prefix("/~") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            let below = decoded(rest)?;
            if goes_above(&below) {
                return Err(ABOVE);
            }
            match &*tidy(&below) {
                "" | "/" => String::new(),
                below => format!("~{below}"),
            }
        }
        _ => tidy(&decoded(path)?),
    };
    Ok(Location::There { server, path })
}

/// Whether there is a `:` before an `@` that is not in an IPv6 address. A password
/// may have a `/` in it, so the whole address counts, unless it begins with a user
/// and a server that leave no room for one. An `@` in a folder is `%40` in an address
/// that Oryn writes.
fn has_password(rest: &str) -> bool {
    let Some((before, _)) = rest.rsplit_once('@') else {
        return false;
    };
    let server = rest.split('/').next().unwrap_or_default();
    if let Some((user, server)) = server.rsplit_once('@')
        && !user.contains(':')
        && port_of(server).is_ok()
    {
        return false;
    }
    let mut colons = before.to_string();
    if let (Some(open), Some(close)) = (before.find('['), before.find(']'))
        && open < close
        && before[open + 1..close].parse::<Ipv6Addr>().is_ok()
    {
        colons.replace_range(open..=close, "");
    }
    colons.contains(':')
}

/// Whether an address that leads nowhere may have a password in it: before an `@`, or
/// where the server should be, as in `me:password`.
fn may_hold_password(rest: &str) -> bool {
    let server = rest.split('/').next().unwrap_or_default();
    let server = server.rsplit_once('@').map_or(server, |(_, server)| server);
    has_password(rest) || (server.contains(':') && port_of(server).is_err())
}

/// The port after the name of the server, if there is one.
fn port_of(server: &str) -> Result<Option<u16>, &'static str> {
    match host_and_port(server)?.1 {
        None | Some("") => Ok(None),
        Some(port) => match port.parse() {
            Ok(port) if port > 0 => Ok(Some(port)),
            _ => Err(NO_PORT),
        },
    }
}

fn host_and_port(server: &str) -> Result<(String, Option<&str>), &'static str> {
    if let Some(rest) = server.strip_prefix('[') {
        let (host, rest) = rest.split_once(']').ok_or(NO_HOST)?;
        let host: Ipv6Addr = host.parse().map_err(|_| NO_HOST)?;
        let port = match rest.strip_prefix(':') {
            None if !rest.is_empty() => return Err(NO_PORT),
            port => port,
        };
        return Ok((host.to_string(), port));
    }
    let (host, port) = match server.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (server, None),
    };
    // Letters of other languages can look like these, or like nothing.
    let fits = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
    if host.is_empty() || !host.chars().all(fits) {
        return Err(NO_HOST);
    }
    Ok((host.to_lowercase(), port))
}

/// The text with what stands for the characters that have a meaning in an address.
/// A `%` that stands for nothing is one.
fn decoded(text: &str) -> Result<String, &'static str> {
    let (bytes, mut out) = (text.as_bytes(), Vec::new());
    let mut i = 0;
    while i < bytes.len() {
        let digit = |at: usize| (*bytes.get(at)? as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(high), Some(low)) = (digit(i + 1), digit(i + 2))
        {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).map_err(|_| ODD)?;
    // A line break would be a command of its own on an FTP server.
    if text.chars().any(char::is_control) {
        return Err(ODD);
    }
    Ok(text)
}

/// Whether a `..` leads out of the folder that the path begins in.
fn goes_above(path: &str) -> bool {
    let mut depth = 0;
    path.split('/').any(|part| {
        depth += match part {
            "" | "." => 0,
            ".." => -1,
            _ => 1,
        };
        depth < 0
    })
}

/// The path without `.`, `..` and slashes that say nothing. One that is empty stays so.
fn tidy(path: &str) -> String {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    match path.is_empty() {
        true => String::new(),
        false => format!("/{}", parts.join("/")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(protocol: Protocol, user: &str, host: &str, port: u16, path: &str) -> Location {
        let server = Server {
            protocol,
            user: user.into(),
            host: host.into(),
            port,
        };
        Location::There {
            server,
            path: path.into(),
        }
    }

    #[test]
    fn an_address_may_leave_out_the_user_the_port_and_the_folder() {
        use Protocol::{Ftp, Ftps, Sftp};
        for (address, right) in [
            ("sftp://box", there(Sftp, "me", "box", 22, "")),
            (" SFTP://Box/ ", there(Sftp, "me", "box", 22, "/")),
            ("ftps://a@box:990", there(Ftps, "a", "box", 990, "")),
            (
                "ftp://box:/pub/",
                there(Ftp, "anonymous", "box", 21, "/pub"),
            ),
            ("ftps://box", there(Ftps, "me", "box", 21, "")),
            ("\"sftp://box/a\"", there(Sftp, "me", "box", 22, "/a")),
            ("sftp://box/~", there(Sftp, "me", "box", 22, "")),
            ("sftp://box/~/", there(Sftp, "me", "box", 22, "")),
            (
                "sftp://box/~/a/../b ~/",
                there(Sftp, "me", "box", 22, "~/b ~"),
            ),
            ("sftp://box/%7E/a", there(Sftp, "me", "box", 22, "/~/a")),
            ("sftp://box/~a", there(Sftp, "me", "box", 22, "/~a")),
            (
                "sftp://a@box:2222/b@c",
                there(Sftp, "a", "box", 2222, "/b@c"),
            ),
            (
                "sftp://a@[::1]:22/b:c@d",
                there(Sftp, "a", "::1", 22, "/b:c@d"),
            ),
            (
                "sftp://@box/a/./b//../c",
                there(Sftp, "me", "box", 22, "/a/c"),
            ),
            ("sftp://box/../..", there(Sftp, "me", "box", 22, "/")),
            ("sftp://[::1]:2222/a", there(Sftp, "me", "::1", 2222, "/a")),
            ("ftp://a@[FE80::1]", there(Ftp, "a", "fe80::1", 21, "")),
            (
                "sftp://a%40b@box/50%25%2f/100%",
                there(Sftp, "a@b", "box", 22, "/50%/100%"),
            ),
            (
                "sftp://box/a%20b/ü%C3%BC?#x",
                there(Sftp, "me", "box", 22, "/a b/üü?#x"),
            ),
            ("sftp://[::1]/a@b", there(Sftp, "me", "::1", 22, "/a@b")),
        ] {
            assert_eq!(read(address, "me"), Some(Ok(right.clone())), "{address}");
            assert_eq!(read(&right.to_string(), "no"), Some(Ok(right)), "{address}");
        }
    }

    #[test]
    fn a_path_of_this_computer_is_no_address() {
        for path in [
            "",
            "/",
            "/srv",
            "~",
            "~/a",
            "sftp:/box",
            "http://box",
            "C:\\",
            "/sftp://a",
            "/srv/a:b@c",
            "/srv//a:b@c",
            "~//a:b@c",
            "docs/a:b@c",
            "//server/share",
            "//server/share/a:b@c",
            "//me@server/share",
            "\\\\server\\share\\a@b",
            "\\\\server\\share\\a:b@c",
            "\\\\?\\C:\\a@b",
            "//./C:/a@b",
            "C:\\a@b",
            "C:/a:b@c",
            "ssh://me@box/a",
            "http://box:80/a",
            "tag:Red",
        ] {
            assert_eq!(read(path, "me"), None, "{path}");
        }
    }

    #[test]
    fn a_password_in_an_address_is_found_wherever_it_is() {
        for address in [
            "sftp://me:pw@box",
            "sftp://me:@box/a",
            "ftp://:pw@box",
            "sftp://me:p/w@box",
            "sftp://me:1/2@box",
            "sftp://me:p@w@box",
            "sftp://me:p[w@box",
            "sftp://me:[::1]@box",
            "sftp://me:pw@[::1]:22/a",
            "sftp://me@corp:pw@box",
            "sftp://me@corp:12pw/3@box",
            "\"sftp://me:pw@box\"",
            "\"sftp://me:pw@box",
            "ssh://me:pw@box",
            "ssh://me:pw/srv",
            "sftp:/me:pw@box",
            "sftp:me:pw@box",
            "sftp:/me:pw",
            "me:pw@box",
            "sftp//me:pw@box",
            "sftp//me:p/w@box/srv",
            "SFTP///me:pw@box",
            "sftp;//me:pw@box",
            "sftp\\\\me:pw@box",
            "sftp:\\\\me:pw@box",
            "ssh//me:pw@box",
            "//me:pw@box",
            "//me:pw@box/srv",
            "//:pw@box",
            "\\\\me:pw@box",
        ] {
            let wrong = Wrong {
                words: PASSWORD,
                secret: true,
            };
            assert_eq!(read(address, "me"), Some(Err(wrong)), "{address}");
        }
        // It is where the port would be, or nothing is where it should be.
        for address in [
            "sftp://me:pw",
            "sftp://me:pw/srv",
            "sftp://me:123456",
            "sftp://:pw",
            "sftp://m e:pw",
        ] {
            let wrong = read(address, "me").and_then(Result::err);
            assert!(wrong.is_some_and(|wrong| wrong.secret), "{address}");
        }
    }

    /// The field loses an address that may hold a password. One with a port holds none.
    #[test]
    fn an_address_with_a_port_stays_to_be_changed() {
        for address in [
            "sftp://me@box:22/~/..",
            "ftp://box:21/a%0D%0ADELE b",
            "ftp://[::1]:21/%FF",
        ] {
            let found = read(address, "me").and_then(Result::err);
            assert!(found.is_some_and(|wrong| !wrong.secret), "{address}");
        }
    }

    #[test]
    fn an_address_that_leads_nowhere_says_why() {
        for (address, wrong) in [
            ("sftp://", NO_HOST),
            ("sftp:///srv", NO_HOST),
            ("sftp://me@", NO_HOST),
            ("sftp://a b", NO_HOST),
            ("sftp://::1/a", NO_HOST),
            ("sftp://[::1", NO_HOST),
            ("sftp://[box]", NO_HOST),
            ("sftp://[::1]22", NO_PORT),
            ("sftp://box:0", NO_PORT),
            ("sftp://box:ssh", NO_PORT),
            ("sftp://box:65536", NO_PORT),
            ("sftp://box/~/..", ABOVE),
            ("sftp://box/~/../b", ABOVE),
            ("sftp://box/~/a/../../b", ABOVE),
            ("sftp://box/~/%2E%2E", ABOVE),
            ("ftp://box/a%0D%0ADELE b", ODD),
            ("ftp://a%0Ab@box", ODD),
            ("ftp://box/%FF", ODD),
            ("sftp://a%E2%80%AEb@box", ODD),
            ("sftp://a\u{3164}b@box", ODD),
            ("sftp://bo\u{3164}x", NO_HOST),
            ("sftp://b\u{43e}x", NO_HOST),
        ] {
            let found = read(address, "me").and_then(Result::err);
            assert_eq!(found.map(|found| found.words), Some(wrong), "{address}");
        }
        let nobody = read("sftp://box", "").and_then(Result::err);
        assert_eq!(nobody.map(|found| found.words), Some(NO_USER));
        assert!(read("ftp://box", "").is_some_and(|found| found.is_ok()));
    }
}
